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
  const intervals: Array<[number, number]> = [];
  for (const event of events) {
    if (event.allDay) continue;
    const rawStart = new Date(event.startAt).getTime();
    const rawEnd = new Date(event.endAt).getTime();
    if (!Number.isFinite(rawStart) || !Number.isFinite(rawEnd) || rawEnd <= rawStart) continue;
    const start = Math.max(rawStart, dayStart);
    const end = Math.min(rawEnd, dayEnd);
    if (end > start) intervals.push([start, end]);
  }
  if (!intervals.length) return 0;
  intervals.sort((left, right) => left[0] - right[0]);
  let total = 0;
  let [start, end] = intervals[0];
  for (let i = 1; i < intervals.length; i++) {
    const [nextStart, nextEnd] = intervals[i];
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
  const items: PositionedInterval<T>[] = [];
  for (const event of events) {
    if (event.allDay) continue;
    const start = new Date(event.startAt);
    const end = new Date(event.endAt);
    const startMs = start.getTime();
    const endMs = end.getTime();
    if (!(endMs > startMs && startMs < dayEnd && endMs > dayStart)) continue;

    const startMinute = startMs <= dayStart ? 0 : start.getHours() * 60 + start.getMinutes();
    let endMinute = endMs >= dayEnd ? 1440 : end.getHours() * 60 + end.getMinutes();
    // A repeated wall-clock hour during a DST fall-back cannot be shown faithfully on
    // a fixed 24-hour grid. Keep the event visible using its elapsed duration instead.
    if (endMinute <= startMinute) {
      const elapsedMinutes = Math.max(
        1,
        Math.ceil((Math.min(endMs, dayEnd) - Math.max(startMs, dayStart)) / 60_000),
      );
      endMinute = Math.min(1440, startMinute + elapsedMinutes);
    }
    if (endMinute > startMinute) {
      items.push({ event, startMinute, endMinute, column: 0, columns: 1 });
    }
  }
  items.sort((a, b) => a.startMinute - b.startMinute || b.endMinute - a.endMinute);

  let group: PositionedInterval<T>[] = [];
  let groupEnd = -1;
  const finish = () => {
    if (group.length === 0) return;
    let count = 1;
    for (const item of group) {
      if (item.column + 1 > count) count = item.column + 1;
    }
    for (const item of group) item.columns = count;
  };
  for (const item of items) {
    if (item.startMinute >= groupEnd) {
      finish();
      group = [];
      groupEnd = -1;
    }
    const used = new Set<number>();
    for (const other of group) {
      if (other.endMinute > item.startMinute) used.add(other.column);
    }
    while (used.has(item.column)) item.column++;
    group.push(item);
    groupEnd = Math.max(groupEnd, item.endMinute);
  }
  finish();
  return items;
}
