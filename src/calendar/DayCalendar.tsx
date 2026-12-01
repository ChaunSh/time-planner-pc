import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Icon } from "../components/Icon";
import { usePreferences } from "../i18n";
import type { CalendarEvent } from "../types";
import { EventHoverCard } from "./EventHoverCard";
import { intersectsDay, positionDayIntervals } from "./dayIntervals";
import { formatLongDate, formatTime, isSameDay, parseEventDate } from "./date";

const HOUR_HEIGHT = 64;

interface DayCalendarProps {
  day: Date;
  events: CalendarEvent[];
  startHour: number;
  endHour: number;
  onToggleComplete: (event: CalendarEvent) => void;
  onSelectEvent: (event: CalendarEvent) => void;
}

export function DayCalendar({ day, events, startHour, endHour, onToggleComplete, onSelectEvent }: DayCalendarProps) {
  const { language, t } = usePreferences();
  const locale = language === "zh" ? "zh-CN" : "en-US";
  const today = new Date();
  const [hovered, setHovered] = useState<{ event: CalendarEvent; anchor: DOMRect } | null>(null);
  const hoverCloseTimer = useRef<number | null>(null);

  const cancelHoverClose = useCallback(() => {
    if (hoverCloseTimer.current !== null) {
      window.clearTimeout(hoverCloseTimer.current);
      hoverCloseTimer.current = null;
    }
  }, []);

  const showHover = useCallback(
    (event: CalendarEvent, anchor: DOMRect) => {
      cancelHoverClose();
      setHovered({ event, anchor });
    },
    [cancelHoverClose],
  );

  const scheduleHoverClose = useCallback(() => {
    cancelHoverClose();
    hoverCloseTimer.current = window.setTimeout(() => {
      setHovered(null);
      hoverCloseTimer.current = null;
    }, 180);
  }, [cancelHoverClose]);

  useEffect(() => () => cancelHoverClose(), [cancelHoverClose]);
  const hours = useMemo(
    () => Array.from({ length: endHour - startHour + 1 }, (_, index) => startHour + index),
    [startHour, endHour],
  );
  const dayEvents = useMemo(
    () => events.filter((event) => intersectsDay(event, day)),
    [day, events],
  );
  const allDay = useMemo(() => dayEvents.filter((event) => event.allDay), [dayEvents]);
  const timed = useMemo(() => {
    const rangeStart = startHour * 60;
    const rangeEnd = endHour * 60;
    return positionDayIntervals(dayEvents, day)
      .filter((item) => item.endMinute > rangeStart && item.startMinute < rangeEnd)
      .map((item) => {
        const start = Math.max(item.startMinute, rangeStart);
        const end = Math.min(item.endMinute, rangeEnd);
        return {
          ...item,
          top: ((start - rangeStart) / 60) * HOUR_HEIGHT,
          height: Math.max(18, ((end - start) / 60) * HOUR_HEIGHT),
        };
      });
  }, [dayEvents, day, startHour, endHour]);

  const nowTop = ((today.getHours() * 60 + today.getMinutes() - startHour * 60) / 60) * HOUR_HEIGHT;
  const showNow = isSameDay(day, today) && nowTop >= 0 && nowTop <= (endHour - startHour) * HOUR_HEIGHT;

  return (
    <section className="day-calendar" aria-label={formatLongDate(day, locale)}>
      {allDay.length > 0 && (
        <div className="day-calendar__allday">
          <span>{t("calendar.allDay")}</span>
          <div>
            {allDay.map((event) => (
              <button
                key={event.id}
                type="button"
                className={`all-day-chip all-day-chip--${event.eventType}${event.completed ? " is-completed" : ""}`}
                onMouseEnter={(mouseEvent) => showHover(event, mouseEvent.currentTarget.getBoundingClientRect())}
                onMouseLeave={scheduleHoverClose}
                onClick={() => onToggleComplete(event)}
                title={t("calendar.toggleComplete")}
              >
                {event.title}
              </button>
            ))}
          </div>
        </div>
      )}

      <div className="day-calendar__body" style={{ height: (endHour - startHour) * HOUR_HEIGHT }}>
        <div className="week-calendar__times">
          {hours.map((hour) => (
            <span key={hour} style={{ top: (hour - startHour) * HOUR_HEIGHT }}>
              {`${`${hour}`.padStart(2, "0")}:00`}
            </span>
          ))}
        </div>
        <div className="day-calendar__column">
          {hours.slice(0, -1).map((hour) => (
            <span
              key={hour}
              className="hour-line"
              style={{ top: (hour - startHour) * HOUR_HEIGHT }}
            />
          ))}
          {timed.map(({ event, top, height, column, columns }) => {
            const clickable = event.source !== "course" && event.source !== "academic";
            const timeRange = `${formatTime(parseEventDate(event.startAt), locale)}–${formatTime(parseEventDate(event.endAt), locale)}`;
            const densityClass =
              height < 28 ? " calendar-event--tiny" : height < 42 ? " calendar-event--compact" : "";
            return (
              <article
                key={event.id}
                className={`calendar-event calendar-event--${event.eventType}${densityClass}${event.completed ? " is-completed" : ""}${clickable ? " is-clickable" : ""}`}
                style={{
                  top,
                  height,
                  left: `calc(${(column * 100) / columns}% + 2px)`,
                  right: `calc(${((columns - column - 1) * 100) / columns}% + 2px)`,
                }}
                title={`${event.title} · ${timeRange}`}
                role={clickable ? "button" : undefined}
                tabIndex={clickable ? 0 : undefined}
                onMouseEnter={(mouseEvent) => showHover(event, mouseEvent.currentTarget.getBoundingClientRect())}
                onMouseLeave={scheduleHoverClose}
                onFocus={(focusEvent) => showHover(event, focusEvent.currentTarget.getBoundingClientRect())}
                onBlur={scheduleHoverClose}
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
                  style={!clickable ? { visibility: "hidden" } : undefined}
                >
                  {event.completed && <Icon name="check" size={11} />}
                </button>
                <strong>{event.title}</strong>
                <span className="calendar-event__time">{timeRange}</span>
                {event.location && (
                  <span className="calendar-event__location">
                    <Icon name="pin" size={10} />
                    {event.location}
                  </span>
                )}
              </article>
            );
          })}
          {showNow && (
            <span className="now-line" style={{ top: nowTop }} aria-label={t("calendar.currentTime")}>
              <span />
            </span>
          )}
          {timed.length === 0 && allDay.length === 0 && (
            <div className="day-empty">
              <h3>{t("calendar.noUpcoming")}</h3>
              <p>{t("calendar.eventHint")}</p>
            </div>
          )}
        </div>
      </div>
      {hovered && (
        <EventHoverCard
          event={hovered.event}
          anchor={hovered.anchor}
          locale={locale}
          onMouseEnter={cancelHoverClose}
          onMouseLeave={scheduleHoverClose}
        />
      )}
    </section>
  );
}
