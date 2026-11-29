import { courseSessionsToCalendarEvents } from "../calendar/courses";
import { api } from "../services/tauri";
import type { CalendarEvent } from "../types";

interface AndroidWidgetItem {
  title: string;
  time: string;
  location: string;
  allDay: boolean;
}

export interface AndroidWidgetSnapshot {
  generatedAt: string;
  semester: string | null;
  next: AndroidWidgetItem | null;
  later: AndroidWidgetItem[];
  deadline: { title: string; time: string } | null;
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
  const start = new Date(event.allDay ? `${event.startAt}T00:00:00` : event.startAt);
  const end = new Date(event.allDay ? `${event.endAt}T23:59:59` : event.endAt);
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
  const empty: AndroidWidgetSnapshot = {
    generatedAt: now.toISOString(),
    semester: null,
    next: null,
    later: [],
    deadline: null,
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
  const tomorrow = today + 86_400_000;
  const upcoming = [...projected, ...events]
    .map(parseEvent)
    .filter((item): item is NonNullable<ReturnType<typeof parseEvent>> => item !== null)
    .filter((item) => item.end.getTime() > now.getTime())
    .filter((item) => item.start.getTime() >= today && item.start.getTime() < tomorrow)
    .sort((left, right) => left.start.getTime() - right.start.getTime());

  const toItem = (item: (typeof upcoming)[number]): AndroidWidgetItem => ({
    title: item.title,
    time: item.allDay
      ? ""
      : `${timeLabel(item.start, locale)}–${timeLabel(item.end, locale)}`,
    location: item.location,
    allDay: item.allDay,
  });

  const deadline =
    deadlines
      .filter(
        (item) =>
          !item.cancelled &&
          item.submissionStatus !== "submitted" &&
          item.dueAt &&
          new Date(item.allDay ? `${item.dueAt}T23:59:59` : item.dueAt) > now,
      )
      .sort(
        (left, right) =>
          new Date(left.dueAt ?? 0).getTime() - new Date(right.dueAt ?? 0).getTime(),
      )[0] ?? null;

  return {
    generatedAt: now.toISOString(),
    semester: semester.name,
    next: upcoming[0] ? toItem(upcoming[0]) : null,
    later: upcoming.slice(1, 3).map(toItem),
    deadline: deadline
      ? {
          title: deadline.title,
          time: new Intl.DateTimeFormat(locale, {
            month: "short",
            day: "numeric",
            hour: "2-digit",
            minute: "2-digit",
            hour12: false,
          }).format(
            new Date(
              deadline.allDay ? `${deadline.dueAt!}T23:59:59` : deadline.dueAt!,
            ),
          ),
        }
      : null,
  };
}

export async function updateAndroidWidget(locale: string): Promise<void> {
  const snapshot = await loadAndroidWidgetSnapshot(locale);
  await api.writeAndroidWidgetSnapshot(snapshot as unknown as Record<string, unknown>);
}
