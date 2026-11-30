import { useEffect, useMemo, useState } from "react";
import { Icon } from "../components/Icon";
import { courseSessionsToCalendarEvents } from "../calendar/courses";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import { winApi } from "../services/windowsApi";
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
  const parse = (value: string) => new Date(/^\d{4}-\d{2}-\d{2}$/.test(value) ? `${value}T00:00:00` : value);
  const start = parse(event.startAt);
  const end = parse(event.endAt);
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
  const [options, setOptions] = useState({ alwaysOnTop: true, locked: true, compact: false, autoHideFullscreen: false });
  const [optionError, setOptionError] = useState<string | null>(null);
  const [optionBusy, setOptionBusy] = useState(false);

  useEffect(() => {
    let active = true;
    void winApi.getDesktopWidgetOptions().then((value) => { if (active) setOptions(value); })
      .catch((cause) => { if (active) setOptionError(errorMessage(cause)); });
    return () => { active = false; };
  }, []);

  const toggleOption = async (key: keyof typeof options) => {
    if (optionBusy) return;
    setOptionBusy(true);
    try {
      setOptions(await winApi.setDesktopWidgetOptions({ ...options, [key]: !options[key] }));
      setOptionError(null);
    } catch (cause) { setOptionError(errorMessage(cause)); }
    finally { setOptionBusy(false); }
  };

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
        const combined = [...projected, ...events].filter((event) => !event.completed)
          .map(parseEvent)
          .filter((item): item is WidgetItem => item !== null);
        const displayTime = (item: CanvasDeadline) =>
          item.plannedAt ?? item.dueOverrideAt ?? item.dueAt;
        const nextDeadline =
          deadlines
            .filter((item) => {
              const value = displayTime(item);
              return (
                !item.cancelled &&
                item.submissionStatus !== "submitted" &&
                value &&
                new Date(item.allDay && !item.plannedAt ? `${value}T23:59:59` : value) > new Date()
              );
            })
            .sort(
              (left, right) =>
                new Date(displayTime(left) ?? 0).getTime() - new Date(displayTime(right) ?? 0).getTime(),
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
    const tomorrow = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1).getTime();
    const current = now.getTime();
    const upcoming = items
      .filter((item) => item.end.getTime() > current)
      .filter((item) => {
        const start = item.allDay ? startOfDay(item.start).getTime() : item.start.getTime();
        return start < tomorrow && item.end.getTime() > today;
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
    <div className="widget-shell">
      <header className="widget-head" data-tauri-drag-region={options.locked ? undefined : ""}>
        <div>
          <span className="widget-kicker">{t("widget.kicker")}</span>
          <strong>{dateLabel}</strong>
        </div>
        <div className="widget-head-actions">
          <span className="widget-clock">{time(now)}</span>
          {(["alwaysOnTop", "locked", "compact", "autoHideFullscreen"] as const).map((key) => (
            <button key={key} className="widget-close widget-option" type="button"
              aria-label={t(key === "alwaysOnTop" ? "widget.alwaysOnTop" : key === "locked" ? "widget.lockPosition" : key === "compact" ? "widget.compact" : "widget.autoHideFullscreen")}
              title={t(key === "alwaysOnTop" ? "widget.alwaysOnTop" : key === "locked" ? "widget.lockPosition" : key === "compact" ? "widget.compact" : "widget.autoHideFullscreen")}
              aria-pressed={options[key]} disabled={optionBusy} onClick={() => void toggleOption(key)}>
              {key === "alwaysOnTop" ? "↑" : key === "locked" ? "⌖" : key === "compact" ? "▤" : "⛶"}
            </button>
          ))}
          <button
            className="widget-close"
            type="button"
            aria-label={t("widget.hide")}
            onClick={() => void winApi.hideDesktopWidget()}
          >
            <Icon name="close" size={14} />
          </button>
        </div>
      </header>

      {optionError && <p className="widget-muted" role="alert">{optionError}</p>}

      {error ? (
        <p className="widget-muted">{error}</p>
      ) : !semesterName ? (
        <p className="widget-muted">{t("widget.noSemester")}</p>
      ) : next ? (
        <>
          <section className="widget-next">
            <span className="widget-label">{t("widget.next")}</span>
            <h2>{next.title}</h2>
            <p>
              {next.allDay ? t("widget.allDay") : `${time(next.start)} – ${time(next.end)}`}
              {next.location ? ` · ${next.location}` : ""}
            </p>
          </section>

          {!options.compact && remaining.length > 0 && (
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
            }).format(
              new Date(
                deadline.allDay && !deadline.plannedAt
                  ? `${deadline.plannedAt ?? deadline.dueOverrideAt ?? deadline.dueAt!}T23:59:59`
                  : (deadline.plannedAt ?? deadline.dueOverrideAt ?? deadline.dueAt!),
              ),
            )}
          </small>
        </div>
      )}

      <footer className="widget-foot">
        <span>{semesterName ?? t("widget.noSemester")}</span>
        <button type="button" onClick={() => void winApi.openMainWindow()}>
          <Icon name="calendar" size={13} />
          {t("widget.open")}
        </button>
      </footer>
    </div>
  );
}
