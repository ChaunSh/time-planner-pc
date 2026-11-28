import { useMemo } from "react";
import { Icon } from "../components/Icon";
import { usePreferences } from "../i18n";
import { useMediaQuery } from "../hooks/useMediaQuery";
import type { CalendarEvent } from "../types";
import { daysInMonth, isSameDay, startOfMonth } from "./date";

interface MonthCalendarProps {
  month: Date;
  events: CalendarEvent[];
  onSelectDate: (date: Date) => void;
  onAddEvent: () => void;
}

function eventMinutes(event: CalendarEvent): [number, number] | null {
  if (event.allDay) return null;
  const start = new Date(event.startAt);
  const end = new Date(event.endAt);
  if (Number.isNaN(start.getTime()) || Number.isNaN(end.getTime())) return null;
  const startMinutes = start.getHours() * 60 + start.getMinutes();
  const endMinutes = Math.max(startMinutes + 1, end.getHours() * 60 + end.getMinutes());
  return [startMinutes, endMinutes];
}

function occupiedHours(events: CalendarEvent[]): number {
  const intervals = events
    .map(eventMinutes)
    .filter((interval): interval is [number, number] => interval !== null)
    .sort((left, right) => left[0] - right[0]);
  if (intervals.length === 0) return 0;

  let total = 0;
  let [start, end] = intervals[0];
  for (const [nextStart, nextEnd] of intervals.slice(1)) {
    if (nextStart <= end) {
      end = Math.max(end, nextEnd);
    } else {
      total += end - start;
      [start, end] = [nextStart, nextEnd];
    }
  }
  total += end - start;
  return total / 60;
}

function heatLevel(hours: number): number {
  if (hours <= 0) return 0;
  if (hours < 2) return 1;
  if (hours < 4) return 2;
  if (hours < 6) return 3;
  return 4;
}

export function MonthCalendar({ month, events, onSelectDate, onAddEvent }: MonthCalendarProps) {
  const { language, t } = usePreferences();
  const locale = language === "zh" ? "zh-CN" : "en-US";
  const mobile = useMediaQuery("(max-width: 720px)");
  const monthStart = startOfMonth(month);
  const totalDays = daysInMonth(monthStart);
  const offset = (monthStart.getDay() + 6) % 7;
  const today = new Date();

  const eventsByDay = useMemo(() => {
    const map = new Map<string, CalendarEvent[]>();
    for (const event of events) {
      const start = new Date(event.startAt);
      if (Number.isNaN(start.getTime())) continue;
      const key = `${start.getFullYear()}-${start.getMonth()}-${start.getDate()}`;
      const list = map.get(key) ?? [];
      list.push(event);
      map.set(key, list);
    }
    return map;
  }, [events]);

  const weekdays = useMemo(
    () =>
      Array.from({ length: 7 }, (_, index) => {
        const date = new Date(2026, 8, 7 + index);
        return new Intl.DateTimeFormat(locale, { weekday: "short" }).format(date);
      }),
    [locale],
  );

  const cells = Array.from({ length: offset + totalDays }, (_, index) => {
    if (index < offset) return null;
    return new Date(monthStart.getFullYear(), monthStart.getMonth(), index - offset + 1);
  });

  return (
    <section className={`month-calendar${mobile ? " month-calendar--mobile" : ""}`}>
      <header className="month-calendar__head">
        <div>
          <h2>{new Intl.DateTimeFormat(locale, { month: "long", year: "numeric" }).format(monthStart)}</h2>
          <p>{mobile ? t("calendar.monthMobileHint") : t("calendar.monthDesktopHint")}</p>
        </div>
        <button className="btn btn--tonal btn--compact" type="button" onClick={onAddEvent}>
          <Icon name="plus" size={16} />
          {t("calendar.addEvent")}
        </button>
      </header>

      <div className="month-weekdays" aria-hidden="true">
        {weekdays.map((weekday) => (
          <span key={weekday}>{weekday}</span>
        ))}
      </div>

      <div className="month-grid">
        {cells.map((date, index) => {
          if (!date) return <span key={`empty-${index}`} className="month-cell month-cell--empty" />;
          const dayEvents = eventsByDay.get(`${date.getFullYear()}-${date.getMonth()}-${date.getDate()}`) ?? [];
          const hours = occupiedHours(dayEvents);
          const current = isSameDay(date, today);
          const level = heatLevel(hours);

          if (mobile) {
            return (
              <button
                key={date.toISOString()}
                type="button"
                className={`month-mobile-day heat-${level}${current ? " is-today" : ""}`}
                onClick={() => onSelectDate(date)}
                aria-label={`${new Intl.DateTimeFormat(locale, { dateStyle: "long" }).format(date)}, ${t("courses.sessionCount", { count: dayEvents.length })}`}
              >
                <span>{date.getDate()}</span>
                {dayEvents.length > 0 && <i aria-hidden="true" />}
              </button>
            );
          }

          return (
            <button
              key={date.toISOString()}
              type="button"
              className={`month-cell${current ? " is-today" : ""}`}
              onClick={() => onSelectDate(date)}
              aria-label={`${new Intl.DateTimeFormat(locale, { dateStyle: "long" }).format(date)}, ${t("courses.sessionCount", { count: dayEvents.length })}`}
            >
              <span className="month-cell__number">{date.getDate()}</span>
              <div className="month-cell__events">
                {dayEvents.slice(0, 3).map((event) => (
                  <span key={event.id} className={`month-event month-event--${event.eventType}${event.completed ? " is-completed" : ""}`}>
                    <time>
                      {event.allDay
                        ? t("calendar.allDay")
                        : new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit", hour12: false }).format(new Date(event.startAt))}
                    </time>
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
