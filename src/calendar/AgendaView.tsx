import { useMemo } from "react";
import { Icon } from "../components/Icon";
import { EmptyState } from "../components/EmptyState";
import { usePreferences } from "../i18n";
import type { CalendarEvent } from "../types";
import { isSameDay } from "./date";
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

function startOfToday(): Date {
  const date = new Date();
  date.setHours(0, 0, 0, 0);
  return date;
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
  const filtered = useMemo(() => {
    const list = events
      .filter((event) => {
        const start = new Date(event.startAt);
        if (Number.isNaN(start.getTime())) return false;
        const end = new Date(event.endAt);
        if (Number.isNaN(end.getTime())) return false;
        if (!focusDate) return end >= startOfToday();
        return intersectsDay(event, focusDate);
      })
      .sort((left, right) => new Date(left.startAt).getTime() - new Date(right.startAt).getTime());
    return list;
  }, [events, focusDate]);

  const grouped = useMemo(() => {
    const groups: Array<{ date: Date; events: CalendarEvent[] }> = [];
    for (const event of filtered) {
      const date = focusDate ?? new Date(event.startAt);
      const last = groups[groups.length - 1];
      if (last && isSameDay(last.date, date)) {
        last.events.push(event);
      } else {
        groups.push({ date, events: [event] });
      }
    }
    return groups;
  }, [filtered, focusDate]);

  if (filtered.length === 0) {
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
            <h3>
              {new Intl.DateTimeFormat(locale, {
                weekday: "long",
                month: "long",
                day: "numeric",
              }).format(group.date)}
            </h3>
            <span>{t("courses.sessionCount", { count: group.events.length })}</span>
          </header>
          <div className="agenda-group__list">
            {group.events.map((event) => (
              <article key={event.id} className={`agenda-row${event.completed ? " is-completed" : ""}`}>
                {event.source !== "course" && event.source !== "academic" ? (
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
                      : `${new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit", hour12: false }).format(new Date(event.startAt))}–${new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit", hour12: false }).format(new Date(event.endAt))}`}
                    {event.location ? ` · ${event.location}` : ""}
                  </p>
                  {event.description && <p className="agenda-row__description">{event.description}</p>}
                </div>
                <span className={`event-type-pill event-type-pill--${event.eventType}`}>
                  {t(
                    event.eventType === "course"
                      ? "calendar.typeCourse"
                      : event.eventType === "deadline"
                        ? "calendar.typeDeadline"
                        : event.eventType === "exam"
                          ? "calendar.typeExam"
                          : event.eventType === "holiday"
                            ? "calendar.typeHoliday"
                            : event.eventType === "special"
                              ? "calendar.typeSpecial"
                              : "calendar.typePersonal",
                  )}
                </span>
                {event.source !== "canvas" && event.source !== "course" && event.source !== "academic" && (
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
                {event.source !== "canvas" && event.source !== "course" && event.source !== "academic" && (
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
            ))}
          </div>
        </section>
      ))}
    </div>
  );
}
