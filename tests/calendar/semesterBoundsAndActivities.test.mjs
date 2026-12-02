import test from "node:test";
import assert from "node:assert/strict";
import { courseSessionsToCalendarEvents } from "../../src/calendar/courses.ts";
import { expandRecurringEvents } from "../../src/calendar/activities.ts";

const semester = {
  id: "sem-1",
  name: "Fall 2026",
  academicYear: "2026-27",
  startDate: "2026-09-07",
  endDate: "2026-09-21",
  isArchived: false,
  createdAt: "2026-08-01T00:00:00Z",
  updatedAt: "2026-08-01T00:00:00Z",
};

test("course sessions extending outside semester range are clamped and excluded", () => {
  const course = {
    id: "course-1",
    semesterId: "sem-1",
    name: "Algorithms",
    sessions: [
      {
        id: "session-1",
        courseId: "course-1",
        weekday: 1,
        startTime: "09:00",
        endTime: "10:00",
        firstDate: "2026-08-17",
        lastDate: "2026-10-19",
        teachingWeeks: "all",
        classroom: "LT-A",
      },
    ],
  };

  const exceptions = [
    {
      id: "exc-outside",
      classSessionId: "session-1",
      courseId: "course-1",
      originalDate: "2026-09-14",
      exceptionType: "makeup",
      newDate: "2026-10-05",
      newStartTime: "14:00",
      newEndTime: "15:00",
      newClassroom: "LT-B",
      note: null,
      createdAt: "2026-09-01T00:00:00Z",
      updatedAt: "2026-09-01T00:00:00Z",
    },
  ];

  const events = courseSessionsToCalendarEvents([course], semester, exceptions, []);
  const ids = events.map((event) => event.id);
  assert.deepEqual(ids, [
    "course:session-1:2026-09-07",
    "course:session-1:2026-09-14",
    "course:session-1:2026-09-21",
  ]);
});

test("recurring activities expand across weekly, odd and even weeks", () => {
  const baseEvent = {
    id: "act-1",
    title: "Club Sync",
    startAt: "2026-09-07T18:00:00+08:00",
    endAt: "2026-09-07T19:00:00+08:00",
    allDay: false,
    eventType: "activity",
    completed: false,
    location: "Room 101",
    description: "Weekly sync",
    repeatPattern: "odd",
    repeatUntil: "2026-09-28",
  };

  const expanded = expandRecurringEvents([baseEvent], semester, []);
  assert.equal(expanded.length, 2);
  assert.equal(expanded[0].id, "act-1");
  assert.equal(expanded[0].parentEventId, "act-1");
  assert.equal(expanded[1].id, "act-1::2026-09-21");
  assert.equal(expanded[1].parentEventId, "act-1");
});
