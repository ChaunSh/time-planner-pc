import { useMemo } from "react";
import { Icon } from "../components/Icon";
import { EmptyState } from "../components/EmptyState";
import { platformOpenExternalUrl } from "@platform";
import { usePreferences } from "../i18n";
import type { CalendarEvent } from "../types";
import { formatDayHeading, formatTime, isSameDay, parseEventDate } from "./date";
import { intersectsDay } from "./dayIntervals";

interface AgendaViewProps {
  events: CalendarEvent[];
  focusDate: Date | null;
  locale: string;
  onToggleComplete: (event: CalendarEvent) => void;
  onDelete: (event: CalendarEvent) => void;
  onEdit: (event: CalendarEvent) => void;
  onAddEvent: () => void;
}

function startOfTodayMs(): number {
  const date = new Date();
  date.setHours(0, 0, 0, 0);
  return date.getTime();
}

export function AgendaView({
  events,
  focusDate,
  locale,
  onToggleComplete,
  onDelete,
  onEdit,
  onAddEvent,
}: AgendaViewProps) {
  const { t } = usePreferences();

  const grouped = useMemo(() => {
    const todayMs = startOfTodayMs();
    const matched: Array<{ event: CalendarEvent; start: Date; startMs: number }> = [];
    for (const event of events) {
      const start = parseEventDate(event.startAt);
      const startMs = start.getTime();
      if (Number.isNaN(startMs)) continue;
      const endMs = parseEventDate(event.endAt).getTime();
      if (Number.isNaN(endMs)) continue;
      if (focusDate ? intersectsDay(event, focusDate) : endMs >= todayMs) {
        matched.push({ event, start, startMs });
      }
    }
    matched.sort((left, right) => left.startMs - right.startMs);

    const groups: Array<{ date: Date; events: CalendarEvent[] }> = [];
    for (const { event, start } of matched) {
      const date = focusDate ?? start;
      const last = groups[groups.length - 1];
      if (last && isSameDay(last.date, date)) {
        last.events.push(event);
      } else {
        groups.push({ date, events: [event] });
      }
    }
    return groups;
  }, [events, focusDate]);

  if (grouped.length === 0) {
    return (
      <div className="view-placeholder">
        <EmptyState
          icon="calendar"
          title={t("calendar.noUpcoming")}
          description={t("calendar.eventHint")}
          actionLabel={t("calendar.addEvent")}
          onAction={onAddEvent}
        />
      </div>
    );
  }

  return (
    <div className="agenda-view">
      {grouped.map((group) => (
        <section key={group.date.toISOString()} className="agenda-group">
          <header className="agenda-group__head">
            <h3>{formatDayHeading(group.date, locale)}</h3>
            <span>{t("calendar.eventCount", { count: group.events.length })}</span>
          </header>
          <div className="agenda-group__list">
            {group.events.map((event) => {
              const editable =
                event.source !== "canvas" && event.source !== "course" && event.source !== "academic";
              const checkable = event.source !== "course" && event.source !== "academic";
              return (
                <article key={event.id} className={`agenda-row${event.completed ? " is-completed" : ""}`}>
                  {checkable ? (
                    <button
                      type="button"
                      className={`agenda-check${event.completed ? " is-checked" : ""}`}
                      onClick={() => onToggleComplete(event)}
                      aria-label={t("calendar.toggleComplete")}
                      aria-pressed={event.completed}
                    >
                      {event.completed && <Icon name="check" size={13} />}
                    </button>
                  ) : (
                    <span className="agenda-check agenda-check--static" aria-hidden="true" />
                  )}
                  <span className={`event-dot event-dot--${event.eventType}`} />
                  <div className="agenda-row__copy">
                    <h3>{event.title}</h3>
                    <p>
                      {event.allDay
                        ? t("calendar.allDay")
                        : `${formatTime(parseEventDate(event.startAt), locale)}–${formatTime(parseEventDate(event.endAt), locale)}`}
                      {event.location ? ` · ${event.location}` : ""}
                    </p>
                    {event.description && <p className="agenda-row__description">{event.description}</p>}
                  </div>
                  {event.url && (
                    <button
                      type="button"
                      className="btn btn--tonal btn--compact"
                      onClick={() => void platformOpenExternalUrl(event.url!)}
                      aria-label={t("canvas.openUrl")}
                      title={event.url}
                    >
                      <Icon name="external-link" size={13} />
                      {t("canvas.openUrl")}
                    </button>
                  )}
                  {editable && (
                    <button
                      type="button"
                      className="icon-button icon-button--small agenda-delete"
                      onClick={() => onEdit(event)}
                      aria-label={t("calendar.editEvent")}
                      title={t("calendar.editEvent")}
                    >
                      <Icon name="edit" size={14} />
                    </button>
                  )}
                  {editable && (
                    <button
                      type="button"
                      className="icon-button icon-button--small agenda-delete"
                      onClick={() => onDelete(event)}
                      aria-label={t("calendar.deleteEvent")}
                      title={t("calendar.deleteEvent")}
                    >
                      <Icon name="close" size={14} />
                    </button>
                  )}
                </article>
              );
            })}
          </div>
        </section>
      ))}
    </div>
  );
}
