import { useMemo } from "react";
import { Icon } from "../components/Icon";
import { usePreferences } from "../i18n";
import type { CalendarEvent } from "../types";
import { formatLongDate, formatTime, isSameDay } from "./date";

const START_HOUR = 8;
const END_HOUR = 22;
const HOUR_HEIGHT = 64;

interface DayCalendarProps {
  day: Date;
  events: CalendarEvent[];
  onAddEvent: () => void;
  onToggleComplete: (event: CalendarEvent) => void;
  onSelectEvent: (event: CalendarEvent) => void;
}

export function DayCalendar({ day, events, onAddEvent, onToggleComplete, onSelectEvent }: DayCalendarProps) {
  const { language, t } = usePreferences();
  const locale = language === "zh" ? "zh-CN" : "en-US";
  const today = new Date();
  const hours = useMemo(
    () => Array.from({ length: END_HOUR - START_HOUR + 1 }, (_, index) => START_HOUR + index),
    [],
  );
  const dayEvents = useMemo(
    () => events.filter((event) => isSameDay(new Date(event.startAt), day)),
    [day, events],
  );
  const allDay = dayEvents.filter((event) => event.allDay);
  const timed = dayEvents
    .filter((event) => !event.allDay)
    .map((event) => {
      const start = new Date(event.startAt);
      const end = new Date(event.endAt);
      const startMinutes = start.getHours() * 60 + start.getMinutes();
      const endMinutes = Math.max(startMinutes + 25, end.getHours() * 60 + end.getMinutes());
      return {
        event,
        top: ((startMinutes - START_HOUR * 60) / 60) * HOUR_HEIGHT,
        height: Math.max(30, ((endMinutes - startMinutes) / 60) * HOUR_HEIGHT),
      };
    })
    .filter(({ top }) => top >= 0 && top <= (END_HOUR - START_HOUR) * HOUR_HEIGHT);

  const nowTop = ((today.getHours() * 60 + today.getMinutes() - START_HOUR * 60) / 60) * HOUR_HEIGHT;
  const showNow = isSameDay(day, today) && nowTop >= 0 && nowTop <= (END_HOUR - START_HOUR) * HOUR_HEIGHT;

  return (
    <section className="day-calendar" aria-label={formatLongDate(day, locale)}>
      <div className="day-calendar__head">
        <div>
          <span>{new Intl.DateTimeFormat(locale, { weekday: "long" }).format(day)}</span>
          <h2>{formatLongDate(day, locale)}</h2>
          <p>{t("courses.sessionCount", { count: dayEvents.length })}</p>
        </div>
        <button className="btn btn--tonal" type="button" onClick={onAddEvent}>
          <Icon name="plus" size={17} />
          {t("calendar.addEvent")}
        </button>
      </div>

      {allDay.length > 0 && (
        <div className="day-calendar__allday">
          <span>{t("calendar.allDay")}</span>
          <div>
            {allDay.map((event) => (
              <button
                key={event.id}
                type="button"
                className={`all-day-chip all-day-chip--${event.eventType}${event.completed ? " is-completed" : ""}`}
                onClick={() => onToggleComplete(event)}
                title={t("calendar.toggleComplete")}
              >
                {event.title}
              </button>
            ))}
          </div>
        </div>
      )}

      <div className="day-calendar__body" style={{ height: (END_HOUR - START_HOUR) * HOUR_HEIGHT }}>
        <div className="week-calendar__times">
          {hours.map((hour) => (
            <span key={hour} style={{ top: (hour - START_HOUR) * HOUR_HEIGHT }}>
              {`${`${hour}`.padStart(2, "0")}:00`}
            </span>
          ))}
        </div>
        <div className="day-calendar__column">
          {hours.slice(0, -1).map((hour) => (
            <span
              key={hour}
              className="hour-line"
              style={{ top: (hour - START_HOUR) * HOUR_HEIGHT }}
            />
          ))}
          {timed.map(({ event, top, height }) => (
            <article
              key={event.id}
              className={`calendar-event calendar-event--${event.eventType}${event.completed ? " is-completed" : ""}${event.source !== "course" && event.source !== "academic" ? " is-clickable" : ""}`}
              style={{ top, height }}
              role={event.source !== "course" && event.source !== "academic" ? "button" : undefined}
              tabIndex={event.source !== "course" && event.source !== "academic" ? 0 : undefined}
              onClick={() => onSelectEvent(event)}
              onKeyDown={(keyboardEvent) => {
                if (keyboardEvent.key === "Enter" || keyboardEvent.key === " ") {
                  keyboardEvent.preventDefault();
                  onSelectEvent(event);
                }
              }}
            >
              <button
                type="button"
                className="event-check"
                onClick={(clickEvent) => {
                  clickEvent.stopPropagation();
                  onToggleComplete(event);
                }}
                aria-label={t("calendar.toggleComplete")}
                aria-pressed={event.completed}
                style={event.source === "course" || event.source === "academic" ? { visibility: "hidden" } : undefined}
              >
                {event.completed && <Icon name="check" size={11} />}
              </button>
              <strong>{event.title}</strong>
              <span>
                {formatTime(new Date(event.startAt), locale)}–{formatTime(new Date(event.endAt), locale)}
              </span>
              {event.location && (
                <span className="calendar-event__location">
                  <Icon name="pin" size={10} />
                  {event.location}
                </span>
              )}
            </article>
          ))}
          {showNow && (
            <span className="now-line" style={{ top: nowTop }} aria-label={t("calendar.currentTime")}>
              <span />
            </span>
          )}
          {timed.length === 0 && allDay.length === 0 && (
            <div className="day-empty">
              <h3>{t("calendar.noUpcoming")}</h3>
              <p>{t("calendar.eventHint")}</p>
              <button className="btn btn--filled" type="button" onClick={onAddEvent}>
                <Icon name="plus" size={17} />
                {t("calendar.addEvent")}
              </button>
            </div>
          )}
        </div>
      </div>
    </section>
  );
}
