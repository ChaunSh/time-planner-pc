import type { CalendarEvent, CanvasDeadline } from "../types";

const DEADLINE_DURATION_MS = 30 * 60 * 1000;

/**
 * Canvas deadlines are not calendar rows, so they are projected into the same
 * view model the calendar already renders. `source` keeps completion/delete
 * actions routed to the Canvas deadline table instead of calendar_events.
 */
export function canvasDeadlineToCalendarEvent(deadline: CanvasDeadline): CalendarEvent | null {
  // Priority: user planning time > user real-deadline override > Canvas feed.
  const displayAt = deadline.plannedAt ?? deadline.dueOverrideAt ?? deadline.dueAt;
  if (!displayAt || deadline.cancelled || deadline.removed) return null;

  const allDay = deadline.allDay && !deadline.plannedAt;
  const start = new Date(allDay ? `${displayAt}T00:00:00` : displayAt);
  if (Number.isNaN(start.getTime())) return null;

  const end = new Date(
    allDay ? start.getTime() + 86_400_000 : start.getTime() + DEADLINE_DURATION_MS,
  );

  return {
    id: `canvas:${deadline.id}`,
    title: deadline.title,
    startAt: start.toISOString(),
    endAt: end.toISOString(),
    allDay,
    eventType: "deadline",
    completed: deadline.submissionStatus === "submitted",
    location: deadline.courseName ?? null,
    description: deadline.description ?? null,
    url: deadline.url ?? null,
    source: "canvas",
    canvasDeadlineId: deadline.id,
  };
}
