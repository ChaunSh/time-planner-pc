import { courseSessionsToCalendarEvents } from "../calendar/courses";
import { api } from "../services/tauri";
import type { CalendarEvent } from "../types";

interface AndroidWidgetItem {
  title: string;
  time: string;
  location: string;
  allDay: boolean;
  startMillis: number;
  endMillis: number;
}

export interface AndroidWidgetSnapshot {
  generatedAt: string;
  semester: string | null;
  next: AndroidWidgetItem | null;
  later: AndroidWidgetItem[];
  deadline: { title: string; time: string; dueMillis: number } | null;
  validUntil: number;
  candidates: AndroidWidgetItem[];
  deadlines: Array<{ title: string; time: string; dueMillis: number }>;
}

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
  const parse = (value: string) => new Date(/^\d{4}-\d{2}-\d{2}$/.test(value) ? `${value}T00:00:00` : value);
  const start = parse(event.startAt);
  const end = parse(event.endAt);
  if (Number.isNaN(start.getTime()) || Number.isNaN(end.getTime())) return null;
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

export async function loadAndroidWidgetSnapshot(
  locale: string,
): Promise<AndroidWidgetSnapshot> {
  const now = new Date();
  // Project a bounded horizon while the shared application core is running.
  // Android can filter those occurrences later without reimplementing recurrence.
  const horizon = new Date(now);
  horizon.setDate(horizon.getDate() + 30);
  const empty: AndroidWidgetSnapshot = {
    generatedAt: now.toISOString(),
    semester: null,
    next: null,
    later: [],
    deadline: null,
    validUntil: horizon.getTime(),
    candidates: [],
    deadlines: [],
  };
  const dashboard = await api.getDashboard();
  const semester =
    dashboard.semesters.find((item) => item.id === dashboard.activeSemesterId) ??
    dashboard.semesters.find((item) => !item.isArchived) ??
    dashboard.semesters[0] ??
    null;
  if (!semester) return empty;

  const [courses, exceptions, dates, events, deadlines] = await Promise.all([
    api.listCourses(semester.id),
    api.listScheduleExceptions(semester.id),
    api.listSemesterDates(semester.id),
    api.listEvents(semester.id),
    api.listCanvasDeadlines(),
  ]);
  const projected = courseSessionsToCalendarEvents(courses, semester, exceptions, dates);
  const today = startOfDay(now).getTime();
  const tomorrow = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1).getTime();
  const candidates = [...projected, ...events]
    .filter((event) => !event.completed)
    .map(parseEvent)
    .filter((item): item is NonNullable<ReturnType<typeof parseEvent>> => item !== null)
    .filter((item) => item.end.getTime() > now.getTime())
    .filter((item) => item.start.getTime() < horizon.getTime())
    .sort((left, right) => left.start.getTime() - right.start.getTime());
  const upcoming = candidates.filter((item) => item.start.getTime() < tomorrow && item.end.getTime() > today);

  const toItem = (item: (typeof upcoming)[number]): AndroidWidgetItem => ({
    title: item.title,
    time: item.allDay
      ? ""
      : `${timeLabel(item.start, locale)}–${timeLabel(item.end, locale)}`,
    location: item.location,
    allDay: item.allDay,
    startMillis: item.start.getTime(),
    endMillis: item.end.getTime(),
  });

  const displayDeadline = (item: (typeof deadlines)[number]) =>
    item.plannedAt ?? item.dueOverrideAt ?? item.dueAt;
  const upcomingDeadlines =
    deadlines
      .filter((item) => {
        const value = displayDeadline(item);
        return (
          !item.cancelled &&
          item.submissionStatus !== "submitted" &&
          value &&
          new Date(item.allDay && !item.plannedAt ? `${value}T23:59:59` : value) > now
        );
      })
      .sort(
        (left, right) =>
          new Date(displayDeadline(left) ?? 0).getTime() -
          new Date(displayDeadline(right) ?? 0).getTime(),
      );
  const deadline = upcomingDeadlines[0] ?? null;
  const deadlineItem = (item: typeof upcomingDeadlines[number]) => {
    const due = new Date(
      item.allDay && !item.plannedAt
        ? `${displayDeadline(item)!}T23:59:59`
        : displayDeadline(item)!,
    );
    return { title: item.title, dueMillis: due.getTime(), time: new Intl.DateTimeFormat(locale, {
      month: "short", day: "numeric", hour: "2-digit", minute: "2-digit", hour12: false,
    }).format(due) };
  };

  return {
    generatedAt: now.toISOString(),
    semester: semester.name,
    next: upcoming[0] ? toItem(upcoming[0]) : null,
    later: upcoming.slice(1, 3).map(toItem),
    deadline: deadline ? deadlineItem(deadline) : null,
    validUntil: horizon.getTime(),
    candidates: candidates.map(toItem),
    deadlines: upcomingDeadlines.map(deadlineItem),
  };
}

export async function updateAndroidWidget(locale: string): Promise<void> {
  const snapshot = await loadAndroidWidgetSnapshot(locale);
  await api.writeAndroidWidgetSnapshot(snapshot as unknown as Record<string, unknown>);
}
