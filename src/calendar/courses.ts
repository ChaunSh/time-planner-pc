import type { CalendarEvent, Course, ScheduleException, Semester, SemesterDate } from "../types";
import {
  holidayDates,
  isHolidaySuppressed,
  specialTeachingDates,
  specialTeachingWeekdays,
} from "./semesterDates.ts";
import { effectiveTeachingWeek } from "./teachingWeeks.ts";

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
  const makeupWeekdays = specialTeachingWeekdays(semesterDates);

  const events: CalendarEvent[] = [];
  const existingIds = new Set<string>();

  for (const course of courses) {
    const courseTitle = course.code ? `${course.code} ${course.name}` : course.name;
    for (const session of course.sessions) {
      const rawFirst = parseDateOnly(session.firstDate ?? "") ?? semesterStart;
      const rawLast = parseDateOnly(session.lastDate ?? "") ?? semesterEnd;
      const first = rawFirst < semesterStart ? semesterStart : rawFirst;
      const last = rawLast > semesterEnd ? semesterEnd : rawLast;
      if (last < first || session.weekday < 1 || session.weekday > 7) continue;

      // Advance directly to the first matching weekday and step weekly (+7 days).
      const cursor = new Date(first);
      const firstIsoWeekday = cursor.getDay() === 0 ? 7 : cursor.getDay();
      const delta = (session.weekday - firstIsoWeekday + 7) % 7;
      if (delta > 0) cursor.setDate(cursor.getDate() + delta);

      let guard = 0;
      while (cursor <= last && guard < MAX_OCCURRENCES) {
        if (matchesTeachingWeeks(session.teachingWeeks, effectiveTeachingWeek(semesterStart, cursor, semesterDates))) {
          const dayKey = isoDate(cursor);
          if (!isHolidaySuppressed(dayKey, holidays, specialTeaching)) {
            const start = setTime(cursor, session.startTime);
            const end = setTime(cursor, session.endTime);
            if (start && end && end > start) {
              const id = `course:${session.id}:${dayKey}`;
              events.push({
                id,
                title: courseTitle,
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
              existingIds.add(id);
            }
          }
        }
        cursor.setDate(cursor.getDate() + 7);
        guard += 1;
      }
    }
  }

  // A makeup/special-teaching date can follow another weekday's timetable
  // (for example, a Saturday that follows Monday). Add those sessions even
  // though the date's real weekday differs.
  for (const [date, weekdays] of makeupWeekdays) {
    const cursor = parseDateOnly(date);
    if (!cursor || cursor < semesterStart || cursor > semesterEnd) continue;
    const week = effectiveTeachingWeek(semesterStart, cursor, semesterDates);
    for (const course of courses) {
      const courseTitle = course.code ? `${course.code} ${course.name}` : course.name;
      for (const session of course.sessions) {
        if (!weekdays.has(session.weekday)) continue;
        const rawFirst = parseDateOnly(session.firstDate ?? "") ?? semesterStart;
        const rawLast = parseDateOnly(session.lastDate ?? "") ?? semesterEnd;
        const first = rawFirst < semesterStart ? semesterStart : rawFirst;
        const last = rawLast > semesterEnd ? semesterEnd : rawLast;
        if (cursor < first || cursor > last) continue;
        if (!matchesTeachingWeeks(session.teachingWeeks, week)) continue;
        const id = `course:${session.id}:${date}`;
        if (existingIds.has(id)) continue;
        const start = setTime(cursor, session.startTime);
        const end = setTime(cursor, session.endTime);
        if (!start || !end || end <= start) continue;
        events.push({
          id,
          title: courseTitle,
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
        existingIds.add(id);
      }
    }
  }

  if (exceptions.length === 0) return events;

  const courseMap = new Map<string, Course>();
  const sessionMap = new Map<string, Course["sessions"][number]>();
  for (const course of courses) {
    courseMap.set(course.id, course);
    for (const session of course.sessions) {
      sessionMap.set(session.id, session);
    }
  }

  const removedIds = new Set<string>();
  const addedEvents: CalendarEvent[] = [];

  for (const exception of exceptions) {
    const course = courseMap.get(exception.courseId);
    const session = sessionMap.get(exception.classSessionId);
    if (!course || !session) continue;

    if (exception.exceptionType === "cancelled" || exception.exceptionType === "moved") {
      removedIds.add(`course:${session.id}:${exception.originalDate}`);
    }
    if (exception.exceptionType === "cancelled") continue;

    if (!exception.newDate || !exception.newStartTime || !exception.newEndTime) continue;
    const date = parseDateOnly(exception.newDate);
    if (!date || date < semesterStart || date > semesterEnd) continue;
    const start = setTime(date, exception.newStartTime);
    const end = setTime(date, exception.newEndTime);
    if (!start || !end || end <= start) continue;

    addedEvents.push({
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

  const result = removedIds.size > 0 ? events.filter((event) => !removedIds.has(event.id)) : events;
  if (addedEvents.length > 0) result.push(...addedEvents);
  return result;
}
