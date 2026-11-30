/** A calendar interval uses an exclusive end. */
export interface CalendarInterval {
  startAt: string;
  endAt: string;
  allDay: boolean;
}

export function dayBounds(day: Date): [number, number] {
  return [
    new Date(day.getFullYear(), day.getMonth(), day.getDate()).getTime(),
    new Date(day.getFullYear(), day.getMonth(), day.getDate() + 1).getTime(),
  ];
}

export function intersectsDay(event: CalendarInterval, day: Date): boolean {
  const [start, end] = dayBounds(day);
  const eventStart = new Date(event.startAt).getTime();
  const eventEnd = new Date(event.endAt).getTime();
  return eventEnd > eventStart && eventStart < end && eventEnd > start;
}

export function occupiedHours(events: CalendarInterval[], day: Date): number {
  const [dayStart, dayEnd] = dayBounds(day);
  const intervals = events
    .filter((event) => !event.allDay)
    .map((event): [number, number] => [
      Math.max(new Date(event.startAt).getTime(), dayStart),
      Math.min(new Date(event.endAt).getTime(), dayEnd),
    ])
    .filter(([start, end]) => Number.isFinite(start) && Number.isFinite(end) && end > start)
    .sort((left, right) => left[0] - right[0]);
  if (!intervals.length) return 0;
  let total = 0;
  let [start, end] = intervals[0];
  for (const [nextStart, nextEnd] of intervals.slice(1)) {
    if (nextStart <= end) end = Math.max(end, nextEnd);
    else {
      total += end - start;
      [start, end] = [nextStart, nextEnd];
    }
  }
  return (total + end - start) / 3_600_000;
}

export interface PositionedInterval<T> {
  event: T;
  startMinute: number;
  endMinute: number;
  column: number;
  columns: number;
}

/** Clip intervals to the local day, then assign columns to each overlapping group. */
export function positionDayIntervals<T extends CalendarInterval>(events: T[], day: Date): PositionedInterval<T>[] {
  const [dayStart, dayEnd] = dayBounds(day);
  const items = events.filter((event) => !event.allDay && intersectsDay(event, day)).map((event) => {
    const start = new Date(event.startAt);
    const end = new Date(event.endAt);
    const startMinute = start.getTime() <= dayStart ? 0 : start.getHours() * 60 + start.getMinutes();
    let endMinute = end.getTime() >= dayEnd ? 1440 : end.getHours() * 60 + end.getMinutes();
    // A repeated wall-clock hour during a DST fall-back cannot be shown faithfully on
    // a fixed 24-hour grid. Keep the event visible using its elapsed duration instead.
    if (endMinute <= startMinute && end.getTime() > start.getTime()) {
      const elapsedMinutes = Math.max(1, Math.ceil((Math.min(end.getTime(), dayEnd) - Math.max(start.getTime(), dayStart)) / 60_000));
      endMinute = Math.min(1440, startMinute + elapsedMinutes);
    }
    return { event, startMinute, endMinute, column: 0, columns: 1 };
  }).filter((item) => item.endMinute > item.startMinute)
    .sort((a, b) => a.startMinute - b.startMinute || b.endMinute - a.endMinute);
  let group: typeof items = [];
  let groupEnd = -1;
  const finish = () => {
    const count = Math.max(1, ...group.map((item) => item.column + 1));
    group.forEach((item) => { item.columns = count; });
  };
  for (const item of items) {
    if (item.startMinute >= groupEnd) { finish(); group = []; groupEnd = -1; }
    const used = new Set(group.filter((other) => other.endMinute > item.startMinute).map((other) => other.column));
    while (used.has(item.column)) item.column++;
    group.push(item);
    groupEnd = Math.max(groupEnd, item.endMinute);
  }
  finish();
  return items;
}
