import type { CalendarEvent, Course, Semester } from "../types";

const MAX_OCCURRENCES = 600;

function parseDateOnly(value: string): Date | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(value);
  if (!match) return null;
  const date = new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
  return Number.isNaN(date.getTime()) ? null : date;
}

function setTime(date: Date, value: string): Date | null {
  const match = /^(\d{1,2}):(\d{2})/.exec(value);
  if (!match) return null;
  const result = new Date(date);
  result.setHours(Number(match[1]), Number(match[2]), 0, 0);
  return Number.isNaN(result.getTime()) ? null : result;
}

function isoDate(date: Date): string {
  const year = date.getFullYear();
  const month = `${date.getMonth() + 1}`.padStart(2, "0");
  const day = `${date.getDate()}`.padStart(2, "0");
  return `${year}-${month}-${day}`;
}

/**
 * Expands recurring class sessions into concrete calendar entries. The
 * calendar remains the single view model for courses, personal events and
 * Canvas deadlines.
 */
export function courseSessionsToCalendarEvents(
  courses: Course[],
  semester: Semester,
): CalendarEvent[] {
  const semesterStart = parseDateOnly(semester.startDate);
  const semesterEnd = parseDateOnly(semester.endDate);
  if (!semesterStart || !semesterEnd || semesterEnd < semesterStart) return [];

  const events: CalendarEvent[] = [];
  for (const course of courses) {
    for (const session of course.sessions) {
      const first = parseDateOnly(session.firstDate ?? "") ?? semesterStart;
      const last = parseDateOnly(session.lastDate ?? "") ?? semesterEnd;
      if (last < first) continue;

      const cursor = new Date(first);
      let guard = 0;
      while (cursor <= last && guard < MAX_OCCURRENCES) {
        const isoWeekday = cursor.getDay() === 0 ? 7 : cursor.getDay();
        if (isoWeekday === session.weekday) {
          const start = setTime(cursor, session.startTime);
          const end = setTime(cursor, session.endTime);
          if (start && end && end > start) {
            events.push({
              id: `course:${session.id}:${isoDate(cursor)}`,
              title: course.code ? `${course.code} ${course.name}` : course.name,
              startAt: start.toISOString(),
              endAt: end.toISOString(),
              allDay: false,
              eventType: "course",
              completed: false,
              location: session.classroom ?? null,
              description: course.instructor ?? null,
              source: "course",
              courseId: course.id,
              courseSessionId: session.id,
            });
          }
        }
        cursor.setDate(cursor.getDate() + 1);
        guard += 1;
      }
    }
  }
  return events;
}
