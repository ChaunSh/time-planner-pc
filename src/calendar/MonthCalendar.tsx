import { useMemo } from "react";
import { usePreferences } from "../i18n";
import { useMediaQuery } from "../hooks/useMediaQuery";
import type { CalendarEvent } from "../types";
import { occupiedHours } from "./dayIntervals";
import {
  daysInMonth,
  formatDateStyleLong,
  formatWeekdayShort,
  isSameDay,
  parseEventDate,
  startOfMonth,
} from "./date";

interface MonthCalendarProps {
  month: Date;
  events: CalendarEvent[];
  onSelectDate: (date: Date) => void;
}

function heatLevel(hours: number): number {
  if (hours <= 0) return 0;
  if (hours < 2) return 1;
  if (hours < 4) return 2;
  if (hours < 6) return 3;
  return 4;
}

export function MonthCalendar({ month, events, onSelectDate }: MonthCalendarProps) {
  const { language, t } = usePreferences();
  const locale = language === "zh" ? "zh-CN" : "en-US";
  const mobile = useMediaQuery("(max-width: 720px)");
  const year = month.getFullYear();
  const monthIndex = month.getMonth();
  const monthStart = useMemo(() => startOfMonth(month), [year, monthIndex]);
  const totalDays = daysInMonth(monthStart);
  const offset = (monthStart.getDay() + 6) % 7;
  const today = new Date();

  // Single O(N) pass over events into day buckets instead of O(days * events).
  const eventsByDay = useMemo(() => {
    const buckets: CalendarEvent[][] = Array.from({ length: totalDays + 1 }, () => []);
    const monthStartMs = new Date(year, monthIndex, 1).getTime();
    const monthEndMs = new Date(year, monthIndex, totalDays + 1).getTime();
    for (const event of events) {
      const startMs = parseEventDate(event.startAt).getTime();
      const endMs = parseEventDate(event.endAt).getTime();
      if (!(endMs > startMs && startMs < monthEndMs && endMs > monthStartMs)) continue;

      const clampedStart = new Date(Math.max(startMs, monthStartMs));
      const clampedEnd = new Date(Math.min(endMs, monthEndMs) - 1);
      const firstDay = Math.max(1, clampedStart.getDate());
      const lastDay = Math.min(totalDays, clampedEnd.getDate());
      for (let day = firstDay; day <= lastDay; day++) {
        buckets[day].push(event);
      }
    }
    return buckets;
  }, [events, year, monthIndex, totalDays]);

  const weekdays = useMemo(
    () =>
      Array.from({ length: 7 }, (_, index) => {
        const sample = new Date(2026, 8, 7 + index);
        if (mobile) {
          if (language === "zh") {
            return ["一", "二", "三", "四", "五", "六", "日"][index];
          }
          return new Intl.DateTimeFormat(locale, { weekday: "narrow" }).format(sample);
        }
        return formatWeekdayShort(sample, locale);
      }),
    [locale, language, mobile],
  );

  const cells = useMemo(
    () =>
      Array.from({ length: offset + totalDays }, (_, index) => {
        if (index < offset) return null;
        return new Date(year, monthIndex, index - offset + 1);
      }),
    [offset, totalDays, year, monthIndex],
  );

  return (
    <section className={`month-calendar${mobile ? " month-calendar--mobile" : ""}`}>
      <div className="month-weekdays" aria-hidden="true">
        {weekdays.map((weekday) => (
          <span key={weekday}>{weekday}</span>
        ))}
      </div>

      <div className="month-grid">
        {cells.map((date, index) => {
          if (!date) return <span key={`empty-${index}`} className="month-cell month-cell--empty" />;
          const dayNumber = date.getDate();
          const dayEvents = eventsByDay[dayNumber];
          const current = isSameDay(date, today);
          const ariaLabel = `${formatDateStyleLong(date, locale)}, ${t("courses.sessionCount", { count: dayEvents.length })}`;

          if (mobile) {
            const level = heatLevel(occupiedHours(dayEvents, date));
            return (
              <button
                key={dayNumber}
                type="button"
                className={`month-mobile-day heat-${level}${current ? " is-today" : ""}`}
                onClick={() => onSelectDate(date)}
                aria-label={ariaLabel}
              >
                <span>{dayNumber}</span>
                {dayEvents.length > 0 && <i aria-hidden="true" />}
              </button>
            );
          }

          return (
            <button
              key={dayNumber}
              type="button"
              className={`month-cell${current ? " is-today" : ""}`}
              onClick={() => onSelectDate(date)}
              aria-label={ariaLabel}
            >
              <span className="month-cell__number">{dayNumber}</span>
              <div className="month-cell__events">
                {dayEvents.slice(0, 3).map((event) => (
                  <span
                    key={event.id}
                    className={`month-event month-event--${event.eventType}${event.completed ? " is-completed" : ""}`}
                  >
                    {event.title}
                  </span>
                ))}
                {dayEvents.length > 3 && (
                  <span className="month-more">{t("calendar.moreEvents", { count: dayEvents.length - 3 })}</span>
                )}
              </div>
            </button>
          );
        })}
      </div>
    </section>
  );
}
