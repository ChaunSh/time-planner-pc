import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { intersectsDay, occupiedHours } from '../../src/calendar/dayIntervals.ts';

const event = (start, end, allDay = false) => ({ startAt: new Date(start).toISOString(), endAt: new Date(end).toISOString(), allDay });
const date = (day, hour = 0, minute = 0) => new Date(2026, 10, day, hour, minute);

test('union of overlapping intervals excludes all-day events', () => {
  const events = [event(date(10, 9), date(10, 11)), event(date(10, 10), date(10, 12)), event(date(10), date(11), true)];
  assert.equal(occupiedHours(events, date(10)), 3);
});

test('cross-midnight intervals are clipped to each day and an end at midnight is exclusive', () => {
  const overnight = event(date(10, 23), date(11, 2));
  assert.equal(occupiedHours([overnight], date(10)), 1);
  assert.equal(occupiedHours([overnight], date(11)), 2);
  assert.equal(intersectsDay(overnight, date(11)), true);
  assert.equal(intersectsDay(event(date(10, 20), date(11)), date(11)), false);
});

test('invalid and zero-duration intervals do not contribute', () => {
  assert.equal(occupiedHours([{ startAt: 'invalid', endAt: 'invalid', allDay: false }, event(date(10, 12), date(10, 12))], date(10)), 0);
});

test('day layout clips overnight events and keeps overlapping entries in separate columns', async () => {
  const { positionDayIntervals } = await import('../../src/calendar/dayIntervals.ts');
  const overnight = event(date(10, 23), date(11, 2));
  const overlap = event(date(11, 1), date(11, 3));
  const later = event(date(11, 3), date(11, 4));
  const firstDay = positionDayIntervals([overnight], date(10));
  assert.deepEqual([firstDay[0].startMinute, firstDay[0].endMinute], [1380, 1440]);
  const nextDay = positionDayIntervals([overnight, overlap, later], date(11));
  assert.deepEqual(nextDay.map(({ startMinute, endMinute, column, columns }) => [startMinute, endMinute, column, columns]), [
    [0, 120, 0, 2], [60, 180, 1, 2], [180, 240, 0, 1],
  ]);
});

test('fall-back wall-clock reversal remains visible on the fixed 24-hour grid', async () => {
  const previous = process.env.TZ;
  try {
    process.env.TZ = 'America/New_York';
    const { positionDayIntervals } = await import('../../src/calendar/dayIntervals.ts');
    const fold = { startAt: '2026-11-01T01:50:00-04:00', endAt: '2026-11-01T01:10:00-05:00', allDay: false };
    const positioned = positionDayIntervals([fold], new Date(2026, 10, 1));
    assert.equal(positioned.length, 1);
    assert.deepEqual([positioned[0].startMinute, positioned[0].endMinute], [110, 130]);
    assert.equal(occupiedHours([fold], new Date(2026, 10, 1)), 1 / 3);
  } finally {
    if (previous === undefined) delete process.env.TZ;
    else process.env.TZ = previous;
  }
});
