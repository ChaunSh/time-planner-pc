import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { usePreferences } from "../i18n";
import type { CalendarEvent } from "../types";
import { EventHoverCard } from "./EventHoverCard";
import { intersectsDay, positionDayIntervals } from "./dayIntervals";
import {
  addDays,
  formatLongDate,
  formatTime,
  formatWeekdayShort,
  isSameDay,
  parseEventDate,
} from "./date";

const HOUR_HEIGHT = 64;

interface WeekCalendarProps {
  weekStart: Date;
  events: CalendarEvent[];
  hasSemester: boolean;
  startHour: number;
  endHour: number;
  onCreateSemester: () => void;
  onAddCourse: () => void;
  onSelectEvent: (event: CalendarEvent) => void;
}

interface PositionedEvent {
  event: CalendarEvent;
  top: number;
  height: number;
  column: number;
  columns: number;
}

export function WeekCalendar({
  weekStart,
  events,
  hasSemester,
  startHour,
  endHour,
  onCreateSemester,
  onAddCourse,
  onSelectEvent,
}: WeekCalendarProps) {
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

  const days = useMemo(
    () => Array.from({ length: 7 }, (_, index) => addDays(weekStart, index)),
    [weekStart],
  );
  const hours = useMemo(
    () => Array.from({ length: endHour - startHour + 1 }, (_, index) => startHour + index),
    [startHour, endHour],
  );
  const weekEnd = useMemo(() => addDays(weekStart, 7), [weekStart]);

  const { weekEvents, allDayEvents, timedEvents } = useMemo(() => {
    const startMs = weekStart.getTime();
    const endMs = weekEnd.getTime();
    const filtered: CalendarEvent[] = [];
    const allDay: CalendarEvent[] = [];
    const timed: CalendarEvent[] = [];
    for (const event of events) {
      const start = parseEventDate(event.startAt).getTime();
      const end = parseEventDate(event.endAt).getTime();
      if (start < endMs && end > startMs) {
        filtered.push(event);
        if (event.allDay) allDay.push(event);
        else timed.push(event);
      }
    }
    return { weekEvents: filtered, allDayEvents: allDay, timedEvents: timed };
  }, [events, weekEnd, weekStart]);

  const allDayByDay = useMemo(
    () => days.map((day) => allDayEvents.filter((event) => intersectsDay(event, day))),
    [allDayEvents, days],
  );

  const nowTop = ((today.getHours() * 60 + today.getMinutes() - startHour * 60) / 60) * HOUR_HEIGHT;
  const showNowLine =
    today >= weekStart &&
    today < weekEnd &&
    nowTop >= 0 &&
    nowTop <= (endHour - startHour) * HOUR_HEIGHT;

  const positioned = useMemo(() => {
    const result: Record<number, PositionedEvent[]> = {};
    const rangeStart = startHour * 60;
    const rangeEnd = endHour * 60;
    days.forEach((day, index) => {
      result[index] = positionDayIntervals(timedEvents, day)
        .filter((item) => item.endMinute > rangeStart && item.startMinute < rangeEnd)
        .map((item) => {
          const start = Math.max(item.startMinute, rangeStart);
          const end = Math.min(item.endMinute, rangeEnd);
          return {
            event: item.event,
            top: ((start - rangeStart) / 60) * HOUR_HEIGHT,
            height: Math.max(18, ((end - start) / 60) * HOUR_HEIGHT),
            column: item.column,
            columns: item.columns,
          };
        });
    });
    return result;
  }, [timedEvents, days, startHour, endHour]);

  return (
    <section
      className="week-calendar"
      aria-label={`${formatLongDate(weekStart, locale)} — ${formatLongDate(days[6], locale)}`}
    >
      <div className="week-calendar__head">
        <div className="week-calendar__gutter" />
        {days.map((day) => {
          const current = isSameDay(day, today);
          return (
            <div key={day.toISOString()} className={`week-day-head${current ? " is-today" : ""}`}>
              <span>{formatWeekdayShort(day, locale)}</span>
              <strong>{day.getDate()}</strong>
            </div>
          );
        })}
      </div>

      {allDayEvents.length > 0 && (
        <div className="week-calendar__allday">
          <div className="week-calendar__gutter week-calendar__allday-label">{t("calendar.allDay")}</div>
          {days.map((day, index) => (
            <div key={day.toISOString()} className="week-allday-cell">
              {allDayByDay[index].map((event) => (
                <span
                  key={event.id}
                  className={`all-day-chip all-day-chip--${event.eventType}`}
                  role="button"
                  tabIndex={0}
                  onMouseEnter={(mouseEvent) =>
                    showHover(event, mouseEvent.currentTarget.getBoundingClientRect())
                  }
                  onMouseLeave={scheduleHoverClose}
                  onClick={() => onSelectEvent(event)}
                  onKeyDown={(keyboardEvent) => {
                    if (keyboardEvent.key === "Enter" || keyboardEvent.key === " ") {
                      keyboardEvent.preventDefault();
                      onSelectEvent(event);
                    }
                  }}
                >
                  {event.title}
                </span>
              ))}
            </div>
          ))}
        </div>
      )}

      <div className="week-calendar__body" style={{ height: (endHour - startHour) * HOUR_HEIGHT }}>
        <div className="week-calendar__times">
          {hours.map((hour) => (
            <span key={hour} style={{ top: (hour - startHour) * HOUR_HEIGHT }}>
              {`${`${hour}`.padStart(2, "0")}:00`}
            </span>
          ))}
        </div>

        {days.map((day, index) => (
          <div
            key={day.toISOString()}
            className={`week-day-column${isSameDay(day, today) ? " is-today" : ""}`}
          >
            {hours.slice(0, -1).map((hour) => (
              <span
                key={hour}
                className="hour-line"
                style={{ top: (hour - startHour) * HOUR_HEIGHT }}
              />
            ))}
            {(positioned[index] ?? []).map(({ event, top, height, column, columns }) => {
              const timeRange = `${formatTime(parseEventDate(event.startAt), locale)}–${formatTime(parseEventDate(event.endAt), locale)}`;
              const clickable = event.source !== "course" && event.source !== "academic";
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
                  onMouseEnter={(mouseEvent) =>
                    showHover(event, mouseEvent.currentTarget.getBoundingClientRect())
                  }
                  onMouseLeave={scheduleHoverClose}
                  onFocus={(focusEvent) =>
                    showHover(event, focusEvent.currentTarget.getBoundingClientRect())
                  }
                  onBlur={scheduleHoverClose}
                  onClick={() => onSelectEvent(event)}
                  onKeyDown={(keyboardEvent) => {
                    if (keyboardEvent.key === "Enter" || keyboardEvent.key === " ") {
                      keyboardEvent.preventDefault();
                      onSelectEvent(event);
                    }
                  }}
                >
                  <strong>{event.title}</strong>
                  <span className="calendar-event__time">{timeRange}</span>
                </article>
              );
            })}
            {isSameDay(day, today) && showNowLine && (
              <span className="now-line" style={{ top: nowTop }} aria-label={t("calendar.currentTime")}>
                <span />
              </span>
            )}
          </div>
        ))}

        {hovered && (
          <EventHoverCard
            event={hovered.event}
            anchor={hovered.anchor}
            locale={locale}
            onMouseEnter={cancelHoverClose}
            onMouseLeave={scheduleHoverClose}
          />
        )}

        {weekEvents.length === 0 && (
          <div className="week-empty">
            <span className="week-empty__spark">
              <span />
              <span />
              <span />
            </span>
            <h3>{t("calendar.noClasses")}</h3>
            <p>{t("calendar.noClassesHint")}</p>
            <button
              type="button"
              className="btn btn--filled"
              onClick={hasSemester ? onAddCourse : onCreateSemester}
            >
              {hasSemester ? t("calendar.addCourse") : t("calendar.createSemester")}
            </button>
          </div>
        )}
      </div>
    </section>
  );
}
