import type { DashboardState, Semester } from "../types";

const formatterCache = new Map<string, Intl.DateTimeFormat>();

function getFormatter(
  locale: string,
  key: string,
  options: Intl.DateTimeFormatOptions,
): Intl.DateTimeFormat {
  const cacheKey = `${locale}|${key}`;
  let formatter = formatterCache.get(cacheKey);
  if (!formatter) {
    formatter = new Intl.DateTimeFormat(locale, options);
    formatterCache.set(cacheKey, formatter);
  }
  return formatter;
}

export function parseEventDate(value: string): Date {
  return new Date(/^\d{4}-\d{2}-\d{2}$/.test(value) ? `${value}T00:00:00` : value);
}

export function resolveActiveSemester(dashboard: DashboardState | null): Semester | null {
  if (!dashboard) return null;
  return (
    dashboard.semesters.find((item) => item.id === dashboard.activeSemesterId) ??
    dashboard.semesters.find((item) => !item.isArchived) ??
    dashboard.semesters[0] ??
    null
  );
}

export function startOfWeek(date: Date): Date {
  const value = new Date(date);
  const offset = (value.getDay() + 6) % 7;
  value.setDate(value.getDate() - offset);
  value.setHours(0, 0, 0, 0);
  return value;
}

export function addDays(date: Date, amount: number): Date {
  const value = new Date(date);
  value.setDate(value.getDate() + amount);
  return value;
}

export function isSameDay(left: Date, right: Date): boolean {
  return (
    left.getFullYear() === right.getFullYear() &&
    left.getMonth() === right.getMonth() &&
    left.getDate() === right.getDate()
  );
}

export function formatMonthDay(date: Date, locale: string): string {
  return getFormatter(locale, "monthDay", { month: "short", day: "numeric" }).format(date);
}

export function formatLongDate(date: Date, locale: string): string {
  return getFormatter(locale, "longDate", {
    weekday: "long",
    month: "long",
    day: "numeric",
  }).format(date);
}

export function formatTime(date: Date, locale: string): string {
  return getFormatter(locale, "time24", {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(date);
}

export function formatWeekdayShort(date: Date, locale: string): string {
  return getFormatter(locale, "weekdayShort", { weekday: "short" }).format(date);
}

export function formatMonthYear(date: Date, locale: string): string {
  return getFormatter(locale, "monthYear", { month: "long", year: "numeric" }).format(date);
}

export function formatDateStyleLong(date: Date, locale: string): string {
  return getFormatter(locale, "dateStyleLong", { dateStyle: "long" }).format(date);
}

export function formatDateTimeShort(date: Date, locale: string): string {
  return getFormatter(locale, "dateTimeShort", {
    weekday: "short",
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(date);
}

export function formatMonthDayTime(date: Date, locale: string): string {
  return getFormatter(locale, "monthDayTime", {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(date);
}

export function formatMonthDayWeekday(date: Date, locale: string): string {
  return getFormatter(locale, "monthDayWeekday", {
    month: "short",
    day: "numeric",
    weekday: "short",
  }).format(date);
}

export function formatDayHeading(date: Date, locale: string): string {
  const weekday = getFormatter(locale, "weekdayLong", { weekday: "long" }).format(date);
  if (locale.startsWith("zh")) {
    return `${date.getMonth() + 1}月${date.getDate()}日 ${weekday}`;
  }
  const datePart = getFormatter(locale, "monthLongDay", {
    month: "long",
    day: "numeric",
  }).format(date);
  return `${datePart} ${weekday}`;
}

export function formatDeadlineTime(
  value: string | null | undefined,
  allDay: boolean,
  locale: string,
): string {
  if (!value) return "—";
  const date = new Date(allDay && /^\d{4}-\d{2}-\d{2}$/.test(value) ? `${value}T00:00:00` : value);
  if (Number.isNaN(date.getTime())) return value;
  return allDay ? formatMonthDay(date, locale) : formatMonthDayTime(date, locale);
}

export function toIsoDate(date: Date): string {
  const year = date.getFullYear();
  const month = `${date.getMonth() + 1}`.padStart(2, "0");
  const day = `${date.getDate()}`.padStart(2, "0");
  return `${year}-${month}-${day}`;
}

export function startOfMonth(date: Date): Date {
  return new Date(date.getFullYear(), date.getMonth(), 1);
}

export function daysInMonth(date: Date): number {
  return new Date(date.getFullYear(), date.getMonth() + 1, 0).getDate();
}
