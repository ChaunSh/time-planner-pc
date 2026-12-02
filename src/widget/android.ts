import { invoke } from "@tauri-apps/api/core";
import { expandRecurringEvents } from "../calendar/activities";
import { courseSessionsToCalendarEvents } from "../calendar/courses";
import { formatMonthDayWeekday, parseEventDate, resolveActiveSemester } from "../calendar/date";
import { semesterDatesToCalendarEvents } from "../calendar/semesterDates";
import { api } from "../services/tauri";
import type { AndroidWidgetConfig, CalendarEvent, CanvasDeadline } from "../types";

interface AndroidWidgetItem {
  title: string;
  time: string;
  dateLabel: string;
  location: string;
  allDay: boolean;
  startMillis: number;
  endMillis: number;
}

interface AndroidWidgetTodoItem {
  id: string;
  title: string;
  time: string;
  dueMillis: number;
  displayMillis: number;
  pinned: boolean;
  missed: boolean;
}

interface AndroidWidgetTheme {
  surface: string;
  card: string;
  primary: string;
  onSurface: string;
  body: string;
  muted: string;
  error: string;
}

export interface AndroidWidgetSnapshot {
  generatedAt: string;
  semester: string | null;
  compact: boolean;
  todoMode: string;
  todoAutoDays: number;
  isFutureFallback: boolean;
  next: AndroidWidgetItem | null;
  later: AndroidWidgetItem[];
  deadline: { title: string; time: string; dueMillis: number } | null;
  validUntil: number;
  candidates: AndroidWidgetItem[];
  deadlines: Array<{ title: string; time: string; dueMillis: number }>;
  todos: AndroidWidgetTodoItem[];
  theme?: AndroidWidgetTheme;
}

const DAY_MS = 86_400_000;

function startOfDay(date: Date): Date {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate());
}

function parseEvent(event: CalendarEvent): {
  title: string;
  start: Date;
  end: Date;
  location: string;
  allDay: boolean;
} | null {
  const start = parseEventDate(event.startAt);
  const rawEnd = parseEventDate(event.endAt);
  if (Number.isNaN(start.getTime()) || Number.isNaN(rawEnd.getTime())) return null;
  const end = event.allDay ? new Date(rawEnd.getTime() + DAY_MS - 1) : rawEnd;
  return {
    title: event.title,
    start,
    end,
    location: event.location ?? "",
    allDay: event.allDay,
  };
}

function timeLabel(value: Date, locale: string): string {
  return new Intl.DateTimeFormat(locale, {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(value);
}

function parseDeadlineMs(item: CanvasDeadline, value: string | null | undefined): number | null {
  if (!value) return null;
  const raw =
    item.allDay && !item.plannedAt && !item.dueOverrideAt && /^\d{4}-\d{2}-\d{2}$/.test(value)
      ? `${value}T23:59:59`
      : value;
  const ms = new Date(raw).getTime();
  return Number.isNaN(ms) ? null : ms;
}

function cssColorToHex(value: string): string | null {
  const trimmed = value.trim();
  if (/^#[0-9a-fA-F]{6}$/.test(trimmed)) return trimmed.toLowerCase();
  if (/^#[0-9a-fA-F]{3}$/.test(trimmed)) {
    const [, r, g, b] = trimmed;
    return `#${r}${r}${g}${g}${b}${b}`.toLowerCase();
  }
  const rgbMatch = trimmed.match(/^rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)/);
  if (rgbMatch) {
    const hex = [rgbMatch[1], rgbMatch[2], rgbMatch[3]]
      .map((channel) => Math.max(0, Math.min(255, Number(channel))).toString(16).padStart(2, "0"))
      .join("");
    return `#${hex}`;
  }
  return null;
}

function readCurrentWidgetTheme(): AndroidWidgetTheme | undefined {
  if (typeof document === "undefined" || typeof getComputedStyle === "undefined") return undefined;
  const styles = getComputedStyle(document.documentElement);
  const pick = (name: string) => cssColorToHex(styles.getPropertyValue(name));
  const surface = pick("--surface-container-low");
  const card = pick("--surface-container-lowest");
  const primary = pick("--primary");
  const onSurface = pick("--on-surface");
  const muted = pick("--on-surface-variant");
  const error = pick("--error");
  if (!surface || !card || !primary || !onSurface || !muted || !error) return undefined;
  return {
    surface,
    card,
    primary,
    onSurface,
    body: onSurface,
    muted,
    error,
  };
}

const DEFAULT_CONFIG: AndroidWidgetConfig = {
  mode: "hybrid",
  autoDays: 7,
  pinnedIds: [],
  syncContent: true,
  compact: false,
};

export async function getAndroidWidgetConfig(): Promise<AndroidWidgetConfig> {
  try {
    return await invoke<AndroidWidgetConfig>("get_android_widget_config");
  } catch {
    return DEFAULT_CONFIG;
  }
}

export async function setAndroidWidgetConfig(config: AndroidWidgetConfig): Promise<AndroidWidgetConfig> {
  return invoke<AndroidWidgetConfig>("set_android_widget_config", { config });
}

export async function loadAndroidWidgetSnapshot(
  locale: string,
  configOverride?: AndroidWidgetConfig,
): Promise<AndroidWidgetSnapshot> {
  const config = configOverride ?? (await getAndroidWidgetConfig());
  const now = new Date();
  const nowMs = now.getTime();
  const horizon = new Date(now);
  horizon.setDate(horizon.getDate() + 30);

  const dashboard = await api.getDashboard();
  const semester = resolveActiveSemester(dashboard);

  const [courses, exceptions, dates, events, deadlines] = semester
    ? await Promise.all([
        api.listCourses(semester.id),
        api.listScheduleExceptions(semester.id),
        api.listSemesterDates(semester.id),
        api.listEvents(semester.id),
        api.listCanvasDeadlines(false),
      ])
    : [[], [], [], await api.listEvents(null), await api.listCanvasDeadlines(false)];

  const projected = semester
    ? courseSessionsToCalendarEvents(courses, semester, exceptions, dates)
    : [];
  const academic = semester ? semesterDatesToCalendarEvents(dates) : [];
  const expandedEvents = expandRecurringEvents(events, semester ?? null, dates);
  const today = startOfDay(now).getTime();
  const tomorrow = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1).getTime();

  const candidates = [...projected, ...expandedEvents, ...academic]
    .filter((event) => !event.completed)
    .map(parseEvent)
    .filter((item): item is NonNullable<ReturnType<typeof parseEvent>> => item !== null)
    .filter((item) => item.end.getTime() > nowMs)
    .filter((item) => item.start.getTime() < horizon.getTime())
    .sort((left, right) => left.start.getTime() - right.start.getTime());

  const todayUpcoming = candidates.filter(
    (item) => item.start.getTime() < tomorrow && item.end.getTime() > today,
  );
  const isFutureFallback = todayUpcoming.length === 0 && candidates.length > 0;
  const activeUpcoming = todayUpcoming.length > 0 ? todayUpcoming : candidates;

  const toItem = (item: (typeof candidates)[number]): AndroidWidgetItem => ({
    title: item.title,
    time: item.allDay ? "" : `${timeLabel(item.start, locale)}–${timeLabel(item.end, locale)}`,
    dateLabel: formatMonthDayWeekday(item.start, locale),
    location: item.location,
    allDay: item.allDay,
    startMillis: item.start.getTime(),
    endMillis: item.end.getTime(),
  });

  const pinnedSet = new Set(config.pinnedIds);
  const activeTodos = deadlines.filter(
    (item) => !item.cancelled && !item.removed && item.submissionStatus !== "submitted",
  );

  const formatTodoTime = (ms: number | null) =>
    ms === null
      ? ""
      : new Intl.DateTimeFormat(locale, {
          month: "short",
          day: "numeric",
          hour: "2-digit",
          minute: "2-digit",
          hour12: false,
        }).format(new Date(ms));

  const todos: AndroidWidgetTodoItem[] = activeTodos.map((item) => {
    const dueStr = item.dueOverrideAt ?? item.dueAt ?? null;
    const displayStr = item.plannedAt ?? item.dueOverrideAt ?? item.dueAt ?? null;
    const dueMillis = parseDeadlineMs(item, dueStr) ?? -1;
    const displayMillis = parseDeadlineMs(item, displayStr) ?? dueMillis;
    const missed = dueMillis > 0 && dueMillis < nowMs;
    return {
      id: item.id,
      title: item.title,
      time: formatTodoTime(displayMillis > 0 ? displayMillis : null),
      dueMillis,
      displayMillis,
      pinned: pinnedSet.has(item.id),
      missed,
    };
  });

  const upcomingDeadlines = todos
    .filter((item) => item.displayMillis > nowMs)
    .sort((a, b) => a.displayMillis - b.displayMillis)
    .map((item) => ({ title: item.title, time: item.time, dueMillis: item.displayMillis }));

  return {
    generatedAt: now.toISOString(),
    semester: semester?.name ?? null,
    compact: config.compact,
    todoMode: config.mode,
    todoAutoDays: config.autoDays,
    isFutureFallback,
    next: activeUpcoming[0] ? toItem(activeUpcoming[0]) : null,
    later: activeUpcoming.slice(1, 3).map(toItem),
    deadline: upcomingDeadlines[0] ?? null,
    validUntil: horizon.getTime(),
    candidates: candidates.map(toItem),
    deadlines: upcomingDeadlines,
    todos,
    theme: readCurrentWidgetTheme(),
  };
}

export async function updateAndroidWidget(locale: string, force = false): Promise<void> {
  const config = await getAndroidWidgetConfig();
  if (!force && !config.syncContent) return;
  const snapshot = await loadAndroidWidgetSnapshot(locale, config);
  await api.writeAndroidWidgetSnapshot(snapshot as unknown as Record<string, unknown>);
}
