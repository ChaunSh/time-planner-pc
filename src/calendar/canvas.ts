import type { CalendarEvent, CanvasDeadline } from "../types";

const DEADLINE_DURATION_MS = 30 * 60 * 1000;

/**
 * Canvas deadlines are not calendar rows, so they are projected into the same
 * view model the calendar already renders. `source` keeps completion/delete
 * actions routed to the Canvas deadline table instead of calendar_events.
 */
export function canvasDeadlineToCalendarEvent(deadline: CanvasDeadline): CalendarEvent | null {
  if (!deadline.dueAt || deadline.cancelled) return null;

  const start = new Date(
    deadline.allDay ? `${deadline.dueAt}T00:00:00` : deadline.dueAt,
  );
  if (Number.isNaN(start.getTime())) return null;

  const end = new Date(
    deadline.allDay ? start.getTime() + 86_400_000 : start.getTime() + DEADLINE_DURATION_MS,
  );

  return {
    id: `canvas:${deadline.id}`,
    title: deadline.title,
    startAt: start.toISOString(),
    endAt: end.toISOString(),
    allDay: deadline.allDay,
    eventType: "deadline",
    completed: deadline.submissionStatus === "submitted",
    location: deadline.courseName ?? null,
    description: deadline.description ?? null,
    source: "canvas",
    canvasDeadlineId: deadline.id,
  };
}
