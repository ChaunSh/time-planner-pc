import test from 'node:test';
import assert from 'node:assert/strict';
import { effectiveTeachingWeek } from '../../src/calendar/teachingWeeks.ts';

test('old data retains the automatic calculation, explicit weeks affect only their inclusive range', () => {
  const start = new Date(2026, 8, 1);
  const day = d => new Date(2026, 8, d);
  assert.equal(effectiveTeachingWeek(start, day(8), []), 2);
  const weeks = [{ startDate: '2026-09-08', endDate: '2026-09-14', teachingWeek: 5 }];
  assert.equal(effectiveTeachingWeek(start, day(7), weeks), 1);
  assert.equal(effectiveTeachingWeek(start, day(8), weeks), 5);
  assert.equal(effectiveTeachingWeek(start, day(14), weeks), 5);
  assert.equal(effectiveTeachingWeek(start, day(15), weeks), 3);
  assert.equal(effectiveTeachingWeek(start, day(8), [{ ...weeks[0], teachingWeek: null }]), 2);
});
