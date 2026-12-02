import { expandRecurringEvents } from "../calendar/activities";
import { courseSessionsToCalendarEvents } from "../calendar/courses";
import { parseEventDate, resolveActiveSemester } from "../calendar/date";
import { semesterDatesToCalendarEvents } from "../calendar/semesterDates";
import { api } from "./tauri";
import type { CalendarEvent, CanvasDeadline, ReminderEvent } from "../types";

const HORIZON_DAYS = 14;
const DAY_MS = 86_400_000;
const PAST_LOOKBACK_MS = 10 * 60_000;
const MAX_REMINDER_EVENTS = 240;

function parseDeadlineStartMs(item: CanvasDeadline): number | null {
  const raw = item.plannedAt ?? item.dueOverrideAt ?? item.dueAt ?? null;
  if (!raw) return null;
  const normalized =
    item.allDay && !item.plannedAt && !item.dueOverrideAt && /^\d{4}-\d{2}-\d{2}$/.test(raw)
      ? `${raw}T09:00:00`
      : raw;
  const ms = new Date(normalized).getTime();
  return Number.isNaN(ms) ? null : ms;
}

function eventStartMs(event: CalendarEvent): number | null {
  const start = parseEventDate(event.startAt);
  if (Number.isNaN(start.getTime())) return null;
  if (event.allDay) {
    // Schedule all-day events at 09:00 local time instead of midnight so reminders are useful.
    const morning = new Date(start.getFullYear(), start.getMonth(), start.getDate(), 9, 0, 0, 0);
    return morning.getTime();
  }
  return start.getTime();
}

export async function syncUpcomingReminders(language: "zh" | "en"): Promise<void> {
  const nowMs = Date.now();
  const minMs = nowMs - PAST_LOOKBACK_MS;
  const maxMs = nowMs + HORIZON_DAYS * DAY_MS;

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

  const projectedCourses = semester
    ? courseSessionsToCalendarEvents(courses, semester, exceptions, dates)
    : [];
  const academicDates = semester ? semesterDatesToCalendarEvents(dates) : [];
  const expandedEvents = expandRecurringEvents(events, semester ?? null, dates);

  const collected: ReminderEvent[] = [];
  const seen = new Set<string>();

  const pushUnique = (item: ReminderEvent) => {
    const title = item.title.trim();
    if (!title || item.startMillis < minMs || item.startMillis > maxMs) return;
    const dedupeKey = `${item.id}:${item.startMillis}`;
    if (seen.has(dedupeKey)) return;
    seen.add(dedupeKey);
    collected.push({ ...item, title });
  };

  for (const ev of [...projectedCourses, ...expandedEvents, ...academicDates]) {
    if (ev.completed) continue;
    const startMillis = eventStartMs(ev);
    if (startMillis === null) continue;
    pushUnique({
      id: ev.id,
      title: ev.title,
      startMillis,
      location: ev.location ?? "",
      eventType: ev.eventType ?? "event",
    });
  }

  for (const item of deadlines) {
    if (item.cancelled || item.removed || item.submissionStatus === "submitted") continue;
    const startMillis = parseDeadlineStartMs(item);
    if (startMillis === null) continue;
    pushUnique({
      id: `todo-${item.id}`,
      title: item.title,
      startMillis,
      location: item.courseName ?? "",
      eventType: "deadline",
    });
  }

  collected.sort((a, b) => a.startMillis - b.startMillis);
  await api.syncReminderSchedule(collected.slice(0, MAX_REMINDER_EVENTS), language);
}
