import { useCallback, useEffect, useState } from "react";

export interface CalendarRange {
  startHour: number;
  endHour: number;
}

const START_KEY = "cp.calendar.startHour";
const END_KEY = "cp.calendar.endHour";
const VERSION_KEY = "cp.calendar.rangeVersion";
const RANGE_VERSION = "1";
const EVENT = "courseplanner:calendar-range";

export const DEFAULT_CALENDAR_RANGE: CalendarRange = { startHour: 8, endHour: 20 };

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

function storedNumber(key: string): number | null {
  const raw = window.localStorage.getItem(key);
  if (raw === null || raw.trim() === "") return null;
  const parsed = Number(raw);
  return Number.isFinite(parsed) ? parsed : null;
}

function readRange(): CalendarRange {
  if (typeof window === "undefined") return DEFAULT_CALENDAR_RANGE;
  if (window.localStorage.getItem(VERSION_KEY) !== RANGE_VERSION) {
    return DEFAULT_CALENDAR_RANGE;
  }
  const start = storedNumber(START_KEY);
  const end = storedNumber(END_KEY);
  const startHour = start === null ? DEFAULT_CALENDAR_RANGE.startHour : clamp(Math.round(start), 0, 23);
  const endHour = end === null ? DEFAULT_CALENDAR_RANGE.endHour : clamp(Math.round(end), 1, 24);
  if (startHour >= endHour) return DEFAULT_CALENDAR_RANGE;
  return { startHour, endHour };
}

export function useCalendarRange(): [CalendarRange, (next: CalendarRange) => void] {
  const [range, setRange] = useState<CalendarRange>(readRange);

  useEffect(() => {
    const sync = () => setRange(readRange());
    const onStorage = (event: StorageEvent) => {
      if (event.key === START_KEY || event.key === END_KEY) sync();
    };
    window.addEventListener("storage", onStorage);
    window.addEventListener(EVENT, sync);
    return () => {
      window.removeEventListener("storage", onStorage);
      window.removeEventListener(EVENT, sync);
    };
  }, []);

  const update = useCallback((next: CalendarRange) => {
    const startHour = clamp(Math.round(next.startHour), 0, 23);
    const endHour = clamp(Math.round(next.endHour), 1, 24);
    const safe = startHour < endHour ? { startHour, endHour } : DEFAULT_CALENDAR_RANGE;
    window.localStorage.setItem(START_KEY, String(safe.startHour));
    window.localStorage.setItem(END_KEY, String(safe.endHour));
    window.localStorage.setItem(VERSION_KEY, RANGE_VERSION);
    window.dispatchEvent(new Event(EVENT));
    setRange(safe);
  }, []);

  return [range, update];
}
