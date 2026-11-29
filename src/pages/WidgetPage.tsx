import { useEffect, useMemo, useState } from "react";
import { Icon } from "../components/Icon";
import { courseSessionsToCalendarEvents } from "../calendar/courses";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import type { CalendarEvent, CanvasDeadline } from "../types";

interface WidgetItem {
  id: string;
  title: string;
  start: Date;
  end: Date;
  location?: string | null;
  allDay: boolean;
}

function startOfDay(date: Date): Date {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate());
}

function parseEvent(event: CalendarEvent): WidgetItem | null {
  const start = new Date(event.allDay ? `${event.startAt}T00:00:00` : event.startAt);
  const end = new Date(event.allDay ? `${event.endAt}T23:59:59` : event.endAt);
  if (Number.isNaN(start.getTime()) || Number.isNaN(end.getTime())) return null;
  return {
    id: event.id,
    title: event.title,
    start,
    end,
    location: event.location,
    allDay: event.allDay,
  };
}

export function WidgetPage() {
  const { language, t } = usePreferences();
  const locale = language === "zh" ? "zh-CN" : "en-US";
  const [items, setItems] = useState<WidgetItem[]>([]);
  const [deadline, setDeadline] = useState<CanvasDeadline | null>(null);
  const [now, setNow] = useState(new Date());
  const [semesterName, setSemesterName] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const tick = setInterval(() => setNow(new Date()), 30_000);
    return () => clearInterval(tick);
  }, []);

  useEffect(() => {
    let active = true;
    const load = async () => {
      try {
        const dashboard = await api.getDashboard();
        const semester =
          dashboard.semesters.find((item) => item.id === dashboard.activeSemesterId) ??
          dashboard.semesters.find((item) => !item.isArchived) ??
          dashboard.semesters[0] ??
          null;
        if (!semester) {
          if (active) {
            setSemesterName(null);
            setItems([]);
            setDeadline(null);
          }
          return;
        }
        const [courses, exceptions, dates, events, deadlines] = await Promise.all([
          api.listCourses(semester.id),
          api.listScheduleExceptions(semester.id),
          api.listSemesterDates(semester.id),
          api.listEvents(semester.id),
          api.listCanvasDeadlines(),
        ]);
        const projected = courseSessionsToCalendarEvents(courses, semester, exceptions, dates);
        const combined = [...projected, ...events]
          .map(parseEvent)
          .filter((item): item is WidgetItem => item !== null);
        const nextDeadline =
          deadlines
            .filter(
              (item) =>
                !item.cancelled &&
                item.submissionStatus !== "submitted" &&
                item.dueAt &&
                new Date(item.allDay ? `${item.dueAt}T23:59:59` : item.dueAt) > new Date(),
            )
            .sort(
              (left, right) =>
                new Date(left.dueAt ?? 0).getTime() - new Date(right.dueAt ?? 0).getTime(),
            )[0] ?? null;
        if (active) {
          setSemesterName(semester.name);
          setItems(combined);
          setDeadline(nextDeadline);
          setError(null);
        }
      } catch (cause) {
        if (active) setError(errorMessage(cause));
      }
    };
    void load();
    const timer = setInterval(() => void load(), 60_000);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, []);

  const { next, remaining } = useMemo(() => {
    const today = startOfDay(now).getTime();
    const tomorrow = today + 86_400_000;
    const current = now.getTime();
    const upcoming = items
      .filter((item) => item.end.getTime() > current)
      .filter((item) => {
        const start = item.allDay ? startOfDay(item.start).getTime() : item.start.getTime();
        return start >= today && start < tomorrow;
      })
      .sort((left, right) => left.start.getTime() - right.start.getTime());
    return { next: upcoming[0] ?? null, remaining: upcoming.slice(1, 4) };
  }, [items, now]);

  const time = (value: Date) =>
    new Intl.DateTimeFormat(locale, {
      hour: "2-digit",
      minute: "2-digit",
      hour12: false,
    }).format(value);

  const dateLabel = new Intl.DateTimeFormat(locale, {
    month: "short",
    day: "numeric",
    weekday: "short",
  }).format(now);

  return (
    <div className="widget-shell" data-tauri-drag-region>
      <header className="widget-head" data-tauri-drag-region>
        <div>
          <span className="widget-kicker">{t("widget.kicker")}</span>
          <strong>{dateLabel}</strong>
        </div>
        <div className="widget-head-actions">
          <span className="widget-clock">{time(now)}</span>
          <button
            className="widget-close"
            type="button"
            aria-label={t("widget.hide")}
            onClick={() => void api.hideDesktopWidget()}
          >
            <Icon name="close" size={14} />
          </button>
        </div>
      </header>

      {error ? (
        <p className="widget-muted">{error}</p>
      ) : !semesterName ? (
        <p className="widget-muted">{t("widget.noSemester")}</p>
      ) : next ? (
        <>
          <section className="widget-next" data-tauri-drag-region>
            <span className="widget-label">{t("widget.next")}</span>
            <h2>{next.title}</h2>
            <p>
              {next.allDay ? t("widget.allDay") : `${time(next.start)} – ${time(next.end)}`}
              {next.location ? ` · ${next.location}` : ""}
            </p>
          </section>

          {remaining.length > 0 && (
            <section className="widget-remaining">
              <span className="widget-label">{t("widget.todayRemaining")}</span>
              {remaining.map((item) => (
                <div key={item.id} className="widget-row">
                  <span>{item.allDay ? t("widget.allDay") : time(item.start)}</span>
                  <strong>{item.title}</strong>
                  <small>{item.location ?? ""}</small>
                </div>
              ))}
            </section>
          )}
        </>
      ) : (
        <section className="widget-next">
          <span className="widget-label">{t("widget.next")}</span>
          <h2>{t("widget.noMore")}</h2>
          <p>{semesterName}</p>
        </section>
      )}

      {deadline && (
        <div className="widget-deadline">
          <Icon name="clock" size={13} />
          <span>{t("widget.due")}</span>
          <strong>{deadline.title}</strong>
          <small>
            {new Intl.DateTimeFormat(locale, {
              month: "short",
              day: "numeric",
              hour: "2-digit",
              minute: "2-digit",
              hour12: false,
            }).format(new Date(deadline.allDay ? `${deadline.dueAt!}T23:59:59` : deadline.dueAt!))}
          </small>
        </div>
      )}

      <footer className="widget-foot">
        <span>{semesterName ?? t("widget.noSemester")}</span>
        <button type="button" onClick={() => void api.openMainWindow()}>
          <Icon name="calendar" size={13} />
          {t("widget.open")}
        </button>
      </footer>
    </div>
  );
}
