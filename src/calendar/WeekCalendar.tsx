import { useMemo } from "react";
import { usePreferences } from "../i18n";
import type { CalendarEvent } from "../types";
import { intersectsDay, positionDayIntervals } from "./dayIntervals";
import { addDays, formatLongDate, formatTime, isSameDay, startOfWeek } from "./date";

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

  const days = useMemo(
    () => Array.from({ length: 7 }, (_, index) => addDays(weekStart, index)),
    [weekStart],
  );
  const hours = useMemo(
    () => Array.from({ length: endHour - startHour + 1 }, (_, index) => startHour + index),
    [startHour, endHour],
  );
  const weekEnd = addDays(weekStart, 7);

  const weekEvents = useMemo(
    () =>
      events.filter((event) => {
        const start = new Date(event.startAt).getTime();
        const end = new Date(event.endAt).getTime();
        return start < weekEnd.getTime() && end > weekStart.getTime();
      }),
    [events, weekEnd, weekStart],
  );

  const allDayEvents = weekEvents.filter((event) => event.allDay);
  const timedEvents = weekEvents.filter((event) => !event.allDay);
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
    <section className="week-calendar" aria-label={`${formatLongDate(weekStart, locale)} — ${formatLongDate(addDays(weekStart, 6), locale)}`}>
      <div className="week-calendar__head">
        <div className="week-calendar__gutter" />
        {days.map((day) => {
          const current = isSameDay(day, today);
          return (
            <div key={day.toISOString()} className={`week-day-head${current ? " is-today" : ""}`}>
              <span>{new Intl.DateTimeFormat(locale, { weekday: "short" }).format(day)}</span>
              <strong>{day.getDate()}</strong>
            </div>
          );
        })}
      </div>

      {allDayEvents.length > 0 && (
        <div className="week-calendar__allday">
          <div className="week-calendar__gutter week-calendar__allday-label">{t("calendar.allDay")}</div>
          {days.map((day) => (
            <div key={day.toISOString()} className="week-allday-cell">
              {allDayEvents
                .filter((event) => intersectsDay(event, day))
                .map((event) => (
                  <span
                    key={event.id}
                    className={`all-day-chip all-day-chip--${event.eventType}`}
                    role="button"
                    tabIndex={0}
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
            {(positioned[index] ?? []).map(({ event, top, height, column, columns }) => (
              <article
                key={event.id}
                className={`calendar-event calendar-event--${event.eventType}${event.completed ? " is-completed" : ""}${event.source !== "course" && event.source !== "academic" ? " is-clickable" : ""}`}
                style={{ top, height, left: `calc(${column * 100 / columns}% + 2px)`, right: `calc(${(columns - column - 1) * 100 / columns}% + 2px)` }}
                title={`${event.title} · ${formatTime(new Date(event.startAt), locale)}–${formatTime(new Date(event.endAt), locale)}`}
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
                <strong>{event.title}</strong>
                <span>
                  {formatTime(new Date(event.startAt), locale)}–{formatTime(new Date(event.endAt), locale)}
                </span>
              </article>
            ))}
            {isSameDay(day, today) && showNowLine && (
              <span className="now-line" style={{ top: nowTop }} aria-label={t("calendar.currentTime")}>
                <span />
              </span>
            )}
          </div>
        ))}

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

export function weekStartFor(date: Date): Date {
  return startOfWeek(date);
}
