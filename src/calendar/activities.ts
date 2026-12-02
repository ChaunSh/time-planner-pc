import type { CalendarEvent, Semester, SemesterDate } from "../types";
import { effectiveTeachingWeek } from "./teachingWeeks.ts";

const MAX_OCCURRENCES = 260;
const DEFAULT_HORIZON_DAYS = 180;

function parseDateOnly(value: string): Date | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(value);
  if (!match) return null;
  const date = new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
  return Number.isNaN(date.getTime()) ? null : date;
}

function isoDate(date: Date): string {
  const year = date.getFullYear();
  const month = `${date.getMonth() + 1}`.padStart(2, "0");
  const day = `${date.getDate()}`.padStart(2, "0");
  return `${year}-${month}-${day}`;
}

function matchesRepeat(pattern: string, weekIndex: number): boolean {
  if (pattern === "weekly") return true;
  if (pattern === "odd") return weekIndex % 2 === 1;
  if (pattern === "even") return weekIndex % 2 === 0;
  return false;
}

/**
 * Expands local events that carry a weekly / odd-week / even-week repeat rule
 * into concrete calendar occurrences while preserving single-occurrence events.
 */
export function expandRecurringEvents(
  events: CalendarEvent[],
  semester: Semester | null = null,
  semesterDates: SemesterDate[] = [],
): CalendarEvent[] {
  const semesterStart = semester ? parseDateOnly(semester.startDate) : null;
  const semesterEnd = semester ? parseDateOnly(semester.endDate) : null;
  const expanded: CalendarEvent[] = [];

  for (const event of events) {
    const pattern = event.repeatPattern ?? "none";
    if (pattern !== "weekly" && pattern !== "odd" && pattern !== "even") {
      expanded.push(event);
      continue;
    }

    const baseStart = new Date(event.startAt);
    const baseEnd = new Date(event.endAt);
    if (Number.isNaN(baseStart.getTime()) || Number.isNaN(baseEnd.getTime()) || baseEnd <= baseStart) {
      expanded.push(event);
      continue;
    }
    const durationMs = baseEnd.getTime() - baseStart.getTime();
    const firstDay = new Date(baseStart.getFullYear(), baseStart.getMonth(), baseStart.getDate());

    const explicitUntil = event.repeatUntil ? parseDateOnly(event.repeatUntil) : null;
    const defaultUntil =
      semesterEnd && semesterEnd >= firstDay
        ? semesterEnd
        : new Date(firstDay.getFullYear(), firstDay.getMonth(), firstDay.getDate() + DEFAULT_HORIZON_DAYS);
    const until = explicitUntil ?? defaultUntil;
    if (until < firstDay) {
      expanded.push(event);
      continue;
    }

    const cursor = new Date(firstDay);
    let step = 0;
    while (cursor <= until && step < MAX_OCCURRENCES) {
      const weekNumber =
        semesterStart && cursor >= semesterStart
          ? effectiveTeachingWeek(semesterStart, cursor, semesterDates)
          : step + 1;
      if (matchesRepeat(pattern, weekNumber)) {
        const occStart = new Date(
          cursor.getFullYear(),
          cursor.getMonth(),
          cursor.getDate(),
          baseStart.getHours(),
          baseStart.getMinutes(),
          baseStart.getSeconds(),
          0,
        );
        const occEnd = new Date(occStart.getTime() + durationMs);
        expanded.push({
          ...event,
          id: step === 0 ? event.id : `${event.id}::${isoDate(cursor)}`,
          parentEventId: event.id,
          startAt: occStart.toISOString(),
          endAt: occEnd.toISOString(),
        });
      }
      cursor.setDate(cursor.getDate() + 7);
      step += 1;
    }
  }

  return expanded;
}
