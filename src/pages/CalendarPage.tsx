import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Icon } from "../components/Icon";
import { EventDialog } from "../components/EventDialog";
import { AgendaView } from "../calendar/AgendaView";
import { canvasDeadlineToCalendarEvent } from "../calendar/canvas";
import { courseSessionsToCalendarEvents } from "../calendar/courses";
import { semesterDatesToCalendarEvents } from "../calendar/semesterDates";
import { DayCalendar } from "../calendar/DayCalendar";
import { MonthCalendar } from "../calendar/MonthCalendar";
import { WeekCalendar } from "../calendar/WeekCalendar";
import {
  addDays,
  formatLongDate,
  formatMonthDay,
  startOfMonth,
  startOfWeek,
} from "../calendar/date";
import { usePreferences } from "../i18n";
import { useCalendarRange } from "../calendar/calendarRange";
import { api, errorMessage } from "../services/tauri";
import type { CalendarEvent, DashboardState } from "../types";

type CalendarView = "day" | "week" | "month" | "agenda";

interface CalendarPageProps {
  widgetDate: Date | null;
  onWidgetDateHandled: () => void;
  dashboard: DashboardState | null;
  loading: boolean;
  error: string | null;
  onRetry: () => void;
  onCreateSemester: () => void;
  onAddCourse: () => void;
  onOpenSemesters: () => void;
}

const views: Array<{ id: CalendarView; labelKey: "calendar.day" | "calendar.week" | "calendar.month" | "calendar.agenda" }> = [
  { id: "day", labelKey: "calendar.day" },
  { id: "week", labelKey: "calendar.week" },
  { id: "month", labelKey: "calendar.month" },
  { id: "agenda", labelKey: "calendar.agenda" },
];

function parseEventDate(value: string): Date {
  return new Date(/^\d{4}-\d{2}-\d{2}$/.test(value) ? `${value}T00:00:00` : value);
}

function formatEventDate(event: CalendarEvent, locale: string): string {
  return new Intl.DateTimeFormat(locale, {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(parseEventDate(event.startAt));
}

const eventTypeKeys: Record<string, "calendar.typePersonal" | "calendar.typeCourse" | "calendar.typeDeadline" | "calendar.typeExam" | "calendar.typeHoliday" | "calendar.typeSpecial"> = {
  personal: "calendar.typePersonal",
  course: "calendar.typeCourse",
  deadline: "calendar.typeDeadline",
  exam: "calendar.typeExam",
  holiday: "calendar.typeHoliday",
  special: "calendar.typeSpecial",
};

export function CalendarPage({
  widgetDate,
  onWidgetDateHandled,
  dashboard,
  loading,
  error,
  onRetry,
  onCreateSemester,
  onAddCourse,
  onOpenSemesters,
}: CalendarPageProps) {
  const { language, t } = usePreferences();
  const [calendarRange] = useCalendarRange();
  const locale = language === "zh" ? "zh-CN" : "en-US";
  const [weekStart, setWeekStart] = useState(() => startOfWeek(new Date()));
  const [dayCursor, setDayCursor] = useState(() => new Date());
  const [monthCursor, setMonthCursor] = useState(() => startOfMonth(new Date()));
  const [agendaDate, setAgendaDate] = useState<Date | null>(null);
  const [view, setView] = useState<CalendarView>(() =>
    typeof window !== "undefined" && window.matchMedia("(max-width: 720px)").matches
      ? "agenda"
      : "week",
  );
  const [events, setEvents] = useState<CalendarEvent[]>([]);
  const requestId = useRef(0);
  const [eventsError, setEventsError] = useState<string | null>(null);
  const [eventDialogOpen, setEventDialogOpen] = useState(false);
  const [editingEvent, setEditingEvent] = useState<CalendarEvent | null>(null);
  const [newEventDate, setNewEventDate] = useState<Date | undefined>();

  useEffect(() => {
    if (!widgetDate) return;
    setDayCursor(widgetDate);
    setWeekStart(startOfWeek(widgetDate));
    setMonthCursor(startOfMonth(widgetDate));
    setAgendaDate(widgetDate);
    setView("agenda");
    onWidgetDateHandled();
  }, [widgetDate, onWidgetDateHandled]);

  const semester = useMemo(() => {
    if (!dashboard) return null;
    return (
      dashboard.semesters.find((item) => item.id === dashboard.activeSemesterId) ??
      dashboard.semesters[0] ??
      null
    );
  }, [dashboard]);

  const loadEvents = useCallback(async () => {
    const request = ++requestId.current;
    if (!semester?.id) {
      setEvents([]);
      return;
    }
    setEventsError(null);
    try {
      const [localEvents, canvasDeadlines, courses, scheduleExceptions, semesterDates] =
        await Promise.all([
          api.listEvents(semester.id),
          api.listCanvasDeadlines(false),
          api.listCourses(semester.id),
          api.listScheduleExceptions(semester.id),
          api.listSemesterDates(semester.id),
        ]);
      const canvasEvents = canvasDeadlines
        .map(canvasDeadlineToCalendarEvent)
        .filter((event): event is CalendarEvent => event !== null);
      const courseEvents = courseSessionsToCalendarEvents(
        courses,
        semester,
        scheduleExceptions,
        semesterDates,
      );
      const academicEvents = semesterDatesToCalendarEvents(semesterDates);
      if (request === requestId.current) {
        setEvents([...localEvents, ...canvasEvents, ...courseEvents, ...academicEvents]);
      }
    } catch (cause) {
      if (request === requestId.current) setEventsError(errorMessage(cause));
    }
  }, [semester]);

  useEffect(() => {
    void loadEvents();
    return () => { requestId.current++; };
  }, [loadEvents]);

  const counts = dashboard?.counts;
  const nextUp = useMemo(() => {
    const now = Date.now();
    return events
      .filter((event) => {
        if (event.completed) return false;
        const start = parseEventDate(event.startAt).getTime();
        const end = event.allDay
          ? parseEventDate(event.endAt).getTime() + 86_400_000 - 1
          : parseEventDate(event.endAt).getTime();
        return Number.isFinite(start) && end >= now;
      })
      .sort(
        (left, right) =>
          parseEventDate(left.startAt).getTime() - parseEventDate(right.startAt).getTime(),
      )[0] ?? null;
  }, [events]);
  const nextUpTime = nextUp
    ? nextUp.allDay
      ? t("calendar.allDay")
      : new Intl.DateTimeFormat(locale, {
          weekday: "short",
          month: "short",
          day: "numeric",
          hour: "2-digit",
          minute: "2-digit",
          hour12: false,
        }).format(parseEventDate(nextUp.startAt))
    : "";
  const weekLabel = `${formatMonthDay(weekStart, locale)} – ${formatMonthDay(addDays(weekStart, 6), locale)}`;
  const monthLabel = new Intl.DateTimeFormat(locale, { month: "long", year: "numeric" }).format(
    monthCursor,
  );

  const headerTitle =
    view === "day"
      ? formatLongDate(dayCursor, locale)
      : view === "month"
        ? monthLabel
        : view === "agenda"
          ? agendaDate
            ? formatLongDate(agendaDate, locale)
            : t("calendar.upcomingTitle")
          : weekLabel;
  const headerSub =
    view === "week"
      ? `${weekStart.getFullYear()}`
      : view === "agenda"
        ? t("calendar.agendaHint")
        : view === "month"
          ? t("calendar.monthHint")
          : undefined;

  const shift = (amount: number) => {
    if (view === "day") {
      setDayCursor((current) => addDays(current, amount));
    } else if (view === "week") {
      setWeekStart((current) => addDays(current, amount * 7));
    } else if (view === "month") {
      setMonthCursor((current) => new Date(current.getFullYear(), current.getMonth() + amount, 1));
    } else {
      setAgendaDate((current) => addDays(current ?? new Date(), amount));
    }
  };

  const goToday = () => {
    const now = new Date();
    setWeekStart(startOfWeek(now));
    setDayCursor(now);
    setMonthCursor(startOfMonth(now));
    setAgendaDate(null);
  };

  const selectView = (next: CalendarView) => {
    const current = view === "day" ? dayCursor : view === "week" ? weekStart : view === "month" ? monthCursor : agendaDate ?? new Date();
    setWeekStart(startOfWeek(current));
    setDayCursor(current);
    setMonthCursor(startOfMonth(current));
    if (next === "agenda") setAgendaDate(null);
    setView(next);
  };

  const openEventFor = (date?: Date) => {
    setNewEventDate(date ?? new Date());
    setEditingEvent(null);
    setEventDialogOpen(true);
  };

  const openEvent = (event: CalendarEvent) => {
    if (event.source === "course" || event.source === "canvas" || event.source === "academic") return;
    setEditingEvent(event);
    setEventDialogOpen(true);
  };

  const handleSaved = async () => {
    await loadEvents();
    onRetry();
  };

  const toggleComplete = async (event: CalendarEvent) => {
    if (event.source === "course" || event.source === "academic") return;
    try {
      if (event.source === "canvas" && event.canvasDeadlineId) {
        await api.setCanvasSubmission(event.canvasDeadlineId, !event.completed);
      } else {
        await api.setEventCompleted(event.id, !event.completed);
      }
      await loadEvents();
      onRetry();
    } catch (cause) {
      setEventsError(errorMessage(cause));
    }
  };

  const removeEvent = async (event: CalendarEvent) => {
    if (event.source === "canvas" || event.source === "course" || event.source === "academic") return;
    if (!window.confirm(t("calendar.deleteConfirm"))) return;
    try {
      await api.deleteEvent(event.id);
      await loadEvents();
      onRetry();
    } catch (cause) {
      setEventsError(errorMessage(cause));
    }
  };

  return (
    <div className="calendar-page">
      <section
        className={`calendar-hero${nextUp ? "" : " calendar-hero--empty"}`}
        aria-label={t("calendar.nextUp")}
      >
        <span className="calendar-hero__shape" aria-hidden="true">
          <Icon name={nextUp ? (nextUp.eventType === "deadline" ? "clock" : "calendar") : "sparkles"} size={30} />
        </span>
        <div className="calendar-hero__copy">
          <span className="eyebrow">
            <span className="eyebrow__dot" />
            {t("calendar.nextUp")}
          </span>
          <h2>{nextUp ? nextUp.title : t("calendar.noUpcoming")}</h2>
          <p>
            {nextUp
              ? `${nextUpTime} · ${t(eventTypeKeys[nextUp.eventType] ?? "calendar.typePersonal")}${nextUp.location ? ` · ${nextUp.location}` : ""}`
              : t("calendar.nextUpHint")}
          </p>
        </div>
        <div className="calendar-hero__actions">
          <button
            className="btn btn--filled btn--compact"
            type="button"
            onClick={() => {
              setAgendaDate(nextUp ? parseEventDate(nextUp.startAt) : null);
              setView("agenda");
            }}
          >
            <Icon name="calendar" size={16} />
            {t("calendar.openAgenda")}
          </button>
          <button
            className="btn btn--text btn--compact"
            type="button"
            onClick={() => openEventFor(nextUp ? parseEventDate(nextUp.startAt) : undefined)}
            disabled={!semester}
          >
            <Icon name="plus" size={16} />
            {t("calendar.addEvent")}
          </button>
        </div>
      </section>

      <div className="calendar-layout">
        <section className="calendar-main">
        <div className="calendar-toolbar">
          <div className="calendar-toolbar__date">
            <div className="date-nav">
              <button
                className="icon-button icon-button--small"
                type="button"
                aria-label={t("calendar.previous")}
                onClick={() => shift(-1)}
              >
                <Icon name="chevron-left" size={18} />
              </button>
              <button className="btn btn--tonal btn--compact" type="button" onClick={goToday}>
                {t("calendar.today")}
              </button>
              <button
                className="icon-button icon-button--small"
                type="button"
                aria-label={t("calendar.next")}
                onClick={() => shift(1)}
              >
                <Icon name="chevron-right" size={18} />
              </button>
            </div>
            <div>
              <h2>{headerTitle}</h2>
              {headerSub && <p>{headerSub}</p>}
            </div>
          </div>

          <div className="calendar-toolbar__actions">
            <div className="view-switch" role="tablist" aria-label={t("calendar.title")}>
              {views.map((item) => (
                <button
                  key={item.id}
                  type="button"
                  role="tab"
                  aria-selected={view === item.id}
                  className={`view-switch__item${view === item.id ? " is-active" : ""}`}
                  onClick={() => selectView(item.id)}
                >
                  {t(item.labelKey)}
                </button>
              ))}
            </div>
            <button
              className="btn btn--tonal btn--compact"
              type="button"
              onClick={() => openEventFor(view === "day" ? dayCursor : view === "month" ? monthCursor : view === "agenda" ? agendaDate ?? undefined : weekStart)}
              disabled={!semester}
            >
              <Icon name="plus" size={16} />
              {t("calendar.addEvent")}
            </button>
          </div>
        </div>

        {eventsError && (
          <div className="banner banner--error" role="alert">
            <span>{t("calendar.eventLoadError")}</span>
            <code>{eventsError}</code>
            <button className="btn btn--text btn--compact" type="button" onClick={() => void loadEvents()}>
              {t("common.retry")}
            </button>
          </div>
        )}

        <div className="calendar-view">
        {error && !dashboard ? (
          <div className="runtime-error">
            <span className="runtime-error__icon">
              <Icon name="monitor" size={26} />
            </span>
            <h2>{t("errors.runtimeTitle")}</h2>
            <p>{t("errors.dashboardLoad")}</p>
            <pre>{error}</pre>
            <button className="btn btn--filled" type="button" onClick={onRetry}>
              {t("common.retry")}
            </button>
            <p className="runtime-error__hint">{t("errors.runtimeHint")}</p>
          </div>
        ) : view === "week" ? (
          <WeekCalendar
            weekStart={weekStart}
            events={events}
            hasSemester={Boolean(semester)}
            startHour={calendarRange.startHour}
            endHour={calendarRange.endHour}
            onCreateSemester={onCreateSemester}
            onAddCourse={onAddCourse}
            onSelectEvent={openEvent}
          />
        ) : view === "day" ? (
          <DayCalendar
            day={dayCursor}
            events={events}
            startHour={calendarRange.startHour}
            endHour={calendarRange.endHour}
            onAddEvent={() => openEventFor(dayCursor)}
            onToggleComplete={(event) => void toggleComplete(event)}
            onSelectEvent={openEvent}
          />
        ) : view === "month" ? (
          <MonthCalendar
            month={monthCursor}
            events={events}
            onSelectDate={(date) => {
              setDayCursor(date);
              setAgendaDate(date);
              setView("agenda");
            }}
            onAddEvent={() => openEventFor(monthCursor)}
          />
        ) : (
          <AgendaView
            events={events}
            focusDate={agendaDate}
            locale={locale}
            onToggleComplete={(event) => void toggleComplete(event)}
            onDelete={(event) => void removeEvent(event)}
            onEdit={openEvent}
            onAddEvent={() => openEventFor(agendaDate ?? undefined)}
          />
        )}

        {loading && !dashboard && (
          <div className="inline-loading" role="status">
            <span className="spinner" />
            {t("common.loading")}
          </div>
        )}
        </div>
      </section>

      <aside className="calendar-rail" aria-label={t("dashboard.semesterSnapshot")}>
        <section className="rail-card rail-card--hero">
          <div className="rail-card__topline">
            <span className="eyebrow">
              <span className="eyebrow__dot" />
              {semester ? t("semesters.active") : t("semesters.noActive")}
            </span>
            <span className="status-badge">{dashboard ? t("status.ready") : t("status.empty")}</span>
          </div>
          <h2>{semester ? semester.name : t("semesters.emptyTitle")}</h2>
          <p>
            {semester
              ? `${semester.academicYear} · ${semester.startDate} → ${semester.endDate}`
              : t("semesters.emptyHint")}
          </p>
          <button
            className={`btn ${semester ? "btn--tonal" : "btn--filled"} btn--full`}
            type="button"
            onClick={semester ? onOpenSemesters : onCreateSemester}
          >
            <Icon name={semester ? "graduation" : "plus"} size={18} />
            {semester ? t("semesters.title") : t("calendar.createSemester")}
          </button>
        </section>

        <section className="rail-card">
          <div className="rail-card__heading">
            <h3>{t("dashboard.semesterSnapshot")}</h3>
            <Icon name="sparkles" size={18} />
          </div>
          <div className="stat-grid">
            <Stat label={t("dashboard.courses")} value={counts?.courses ?? 0} tone="primary" />
            <Stat label={t("dashboard.sessions")} value={counts?.classSessions ?? 0} tone="secondary" />
            <Stat label={t("dashboard.events")} value={counts?.events ?? 0} tone="tertiary" />
            <Stat label={t("dashboard.deadlines")} value={counts?.deadlines ?? 0} tone="neutral" />
          </div>
        </section>

        <section className="rail-card">
          <div className="rail-card__heading">
            <h3>{t("calendar.upcomingTitle")}</h3>
            <span className="count-badge">{dashboard?.upcomingEvents.length ?? 0}</span>
          </div>
          {dashboard?.upcomingEvents.length ? (
            <ul className="upcoming-list">
              {dashboard.upcomingEvents.slice(0, 4).map((event) => (
                <li key={event.id}>
                  <span className={`event-dot event-dot--${event.eventType}`} />
                  <span>
                    <strong className={event.completed ? "is-completed" : undefined}>{event.title}</strong>
                    <small>{formatEventDate(event, locale)}</small>
                  </span>
                </li>
              ))}
            </ul>
          ) : (
            <p className="rail-muted">{t("calendar.noUpcoming")}</p>
          )}
        </section>

        <section className="rail-card rail-card--quiet">
          <span className="quiet-icon">
            <Icon name="shield" size={20} />
          </span>
          <div>
            <h3>{t("dashboard.localFirst")}</h3>
            <p>{t("dashboard.localFirstBody")}</p>
          </div>
        </section>
      </aside>
      </div>

      <EventDialog
        open={eventDialogOpen}
        semesterId={semester?.id}
        event={editingEvent}
        initialDate={newEventDate}
        onClose={() => {
          setEventDialogOpen(false);
          setEditingEvent(null);
        }}
        onSaved={() => void handleSaved()}
      />
    </div>
  );
}

function Stat({ label, value, tone }: { label: string; value: number; tone: string }) {
  return (
    <div className={`stat stat--${tone}`}>
      <strong>{value}</strong>
      <span>{label}</span>
    </div>
  );
}
