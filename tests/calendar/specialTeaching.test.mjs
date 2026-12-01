import test from 'node:test';
import assert from 'node:assert/strict';
import { specialTeachingWeekdays } from '../../src/calendar/semesterDates.ts';
import { courseSessionsToCalendarEvents } from '../../src/calendar/courses.ts';

const semester = { startDate: '2026-09-01', endDate: '2026-12-31' };
const course = {
  id: 'course-1',
  name: 'Mathematics',
  sessions: [{
    id: 'session-1',
    weekday: 1,
    startTime: '09:00',
    endTime: '10:00',
    firstDate: null,
    lastDate: null,
    teachingWeeks: 'all',
    classroom: null,
  }],
};

test('a special teaching Saturday follows the configured weekday timetable', () => {
  const dates = [{
    id: 'special-1',
    kind: 'special_teaching',
    startDate: '2026-09-05',
    endDate: '2026-09-05',
    title: 'Makeup Monday',
    notes: null,
    weekday: 1,
  }];
  assert.deepEqual([...specialTeachingWeekdays(dates)], [
    ['2026-09-05', new Set([1])],
  ]);
  const events = courseSessionsToCalendarEvents([course], semester, [], dates);
  assert.ok(events.some((event) => event.id === 'course:session-1:2026-09-05'));
  assert.ok(events.some((event) => event.id === 'course:session-1:2026-09-07'));
});

test('a special teaching date without a target weekday adds no extra class', () => {
  const dates = [{
    id: 'special-2',
    kind: 'special_teaching',
    startDate: '2026-09-05',
    endDate: '2026-09-05',
    title: 'Makeup',
    notes: null,
  }];
  const events = courseSessionsToCalendarEvents([course], semester, [], dates);
  assert.ok(!events.some((event) => event.id === 'course:session-1:2026-09-05'));
});

test('a special teaching Monday does not duplicate the normal Monday class', () => {
  const dates = [{
    id: 'special-3',
    kind: 'special_teaching',
    startDate: '2026-09-07',
    endDate: '2026-09-07',
    title: 'Teaching Monday',
    notes: null,
    weekday: 1,
  }];
  const events = courseSessionsToCalendarEvents([course], semester, [], dates);
  assert.equal(events.filter((event) => event.id === 'course:session-1:2026-09-07').length, 1);
});
