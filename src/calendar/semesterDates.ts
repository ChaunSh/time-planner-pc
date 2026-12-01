import type { CalendarEvent, SemesterDate } from "../types";

function parseDateOnly(value: string): Date | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value);
  if (!match) return null;
  const date = new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
  return Number.isNaN(date.getTime()) ? null : date;
}

function isoDate(date: Date): string {
  return `${date.getFullYear()}-${`${date.getMonth() + 1}`.padStart(2, "0")}-${`${date.getDate()}`.padStart(2, "0")}`;
}

function datesInRange(entry: SemesterDate): string[] {
  const start = parseDateOnly(entry.startDate);
  const end = parseDateOnly(entry.endDate);
  if (!start || !end || end < start) return [];
  const result: string[] = [];
  const cursor = new Date(start);
  let guard = 0;
  while (cursor <= end && guard < 120) {
    result.push(isoDate(cursor));
    cursor.setDate(cursor.getDate() + 1);
    guard += 1;
  }
  return result;
}

export function holidayDates(dates: SemesterDate[]): Set<string> {
  return new Set(
    dates.filter((entry) => entry.kind === "holiday").flatMap((entry) => datesInRange(entry)),
  );
}

export function specialTeachingDates(dates: SemesterDate[]): Set<string> {
  return new Set(
    dates
      .filter((entry) => entry.kind === "special_teaching")
      .flatMap((entry) => datesInRange(entry)),
  );
}

/** Dates that follow another weekday's timetable (e.g. Saturday makeup for Monday). */
export function specialTeachingWeekdays(dates: SemesterDate[]): Map<string, Set<number>> {
  const result = new Map<string, Set<number>>();
  for (const entry of dates) {
    if (entry.kind !== "special_teaching" || !entry.weekday || entry.weekday < 1 || entry.weekday > 7) {
      continue;
    }
    for (const day of datesInRange(entry)) {
      const weekdays = result.get(day) ?? new Set<number>();
      weekdays.add(entry.weekday);
      result.set(day, weekdays);
    }
  }
  return result;
}

export function isHolidaySuppressed(
  date: string,
  holidays: Set<string>,
  specialTeaching: Set<string>,
): boolean {
  return holidays.has(date) && !specialTeaching.has(date);
}

function eventTypeFor(kind: SemesterDate["kind"]): string {
  if (kind === "holiday") return "holiday";
  if (kind === "special_teaching") return "special";
  if (kind === "exam") return "exam";
  return "personal";
}

export function semesterDatesToCalendarEvents(dates: SemesterDate[]): CalendarEvent[] {
  const events: CalendarEvent[] = [];
  for (const entry of dates) {
    for (const day of datesInRange(entry)) {
      const start = new Date(`${day}T00:00:00`);
      if (Number.isNaN(start.getTime())) continue;
      const end = new Date(start.getTime() + 86_400_000);
      events.push({
        id: `academic:${entry.id}:${day}`,
        title: entry.title,
        startAt: start.toISOString(),
        endAt: end.toISOString(),
        allDay: true,
        eventType: eventTypeFor(entry.kind),
        completed: false,
        location: null,
        description: entry.notes ?? null,
        source: "academic",
      });
    }
  }
  return events;
}
