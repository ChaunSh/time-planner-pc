import type { CalendarEvent, Course, ScheduleException, Semester, SemesterDate } from "../types";
import { holidayDates, isHolidaySuppressed, specialTeachingDates } from "./semesterDates";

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

function weekNumber(semesterStart: Date, date: Date): number {
  const start = Date.UTC(
    semesterStart.getFullYear(),
    semesterStart.getMonth(),
    semesterStart.getDate(),
  );
  const current = Date.UTC(date.getFullYear(), date.getMonth(), date.getDate());
  return Math.floor((current - start) / 86_400_000 / 7) + 1;
}

function matchesTeachingWeeks(pattern: string | null | undefined, week: number): boolean {
  const value = (pattern ?? "all").trim().toLowerCase();
  if (!value || value === "all") return true;
  if (value === "odd") return week % 2 === 1;
  if (value === "even") return week % 2 === 0;
  for (const part of value.split(",")) {
    const [startText, endText] = part.trim().split("-");
    const start = Number(startText);
    const end = endText === undefined ? start : Number(endText);
    if (Number.isInteger(start) && Number.isInteger(end) && start <= week && week <= end) {
      return true;
    }
  }
  return false;
}

/**
 * Expands recurring class sessions into concrete calendar entries. The
 * calendar remains the single view model for courses, personal events and
 * Canvas deadlines.
 */
export function courseSessionsToCalendarEvents(
  courses: Course[],
  semester: Semester,
  exceptions: ScheduleException[] = [],
  semesterDates: SemesterDate[] = [],
): CalendarEvent[] {
  const semesterStart = parseDateOnly(semester.startDate);
  const semesterEnd = parseDateOnly(semester.endDate);
  if (!semesterStart || !semesterEnd || semesterEnd < semesterStart) return [];

  const holidays = holidayDates(semesterDates);
  const specialTeaching = specialTeachingDates(semesterDates);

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
        if (
          isoWeekday === session.weekday &&
          matchesTeachingWeeks(session.teachingWeeks, weekNumber(semesterStart, cursor))
        ) {
          if (isHolidaySuppressed(isoDate(cursor), holidays, specialTeaching)) {
            cursor.setDate(cursor.getDate() + 1);
            guard += 1;
            continue;
          }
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

  for (const exception of exceptions) {
    const course = courses.find((item) => item.id === exception.courseId);
    const session = course?.sessions.find((item) => item.id === exception.classSessionId);
    if (!course || !session) continue;

    if (exception.exceptionType === "cancelled" || exception.exceptionType === "moved") {
      const originalId = `course:${session.id}:${exception.originalDate}`;
      const index = events.findIndex((event) => event.id === originalId);
      if (index >= 0) events.splice(index, 1);
    }
    if (exception.exceptionType === "cancelled") continue;

    if (!exception.newDate || !exception.newStartTime || !exception.newEndTime) continue;
    const date = parseDateOnly(exception.newDate);
    if (!date) continue;
    const start = setTime(date, exception.newStartTime);
    const end = setTime(date, exception.newEndTime);
    if (!start || !end || end <= start) continue;

    events.push({
      id: `course-exception:${exception.id}`,
      title: course.code ? `${course.code} ${course.name}` : course.name,
      startAt: start.toISOString(),
      endAt: end.toISOString(),
      allDay: false,
      eventType: "course",
      completed: false,
      location: exception.newClassroom ?? session.classroom ?? null,
      description: exception.note ?? course.instructor ?? null,
      source: "course",
      courseId: course.id,
      courseSessionId: session.id,
      scheduleExceptionId: exception.id,
    });
  }

  return events;
}
