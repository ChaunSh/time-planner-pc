import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Icon } from "../components/Icon";
import { EventDialog } from "../components/EventDialog";
import { AgendaView } from "../calendar/AgendaView";
import { expandRecurringEvents } from "../calendar/activities";
import { canvasDeadlineToCalendarEvent } from "../calendar/canvas";
import { courseSessionsToCalendarEvents } from "../calendar/courses";
import { semesterDatesToCalendarEvents } from "../calendar/semesterDates";
import { DayCalendar } from "../calendar/DayCalendar";
import { MonthCalendar } from "../calendar/MonthCalendar";
import { WeekCalendar } from "../calendar/WeekCalendar";
import {
  addDays,
  formatDateTimeShort,
  formatDayHeading,
  formatMonthDay,
  formatMonthYear,
  isSameDay,
  parseEventDate,
  resolveActiveSemester,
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
}

const views: Array<{ id: CalendarView; labelKey: "calendar.day" | "calendar.week" | "calendar.month" | "calendar.agenda" }> = [
  { id: "day", labelKey: "calendar.day" },
  { id: "week", labelKey: "calendar.week" },
  { id: "month", labelKey: "calendar.month" },
  { id: "agenda", labelKey: "calendar.agenda" },
];

const eventTypeKeys: Record<
  string,
  | "calendar.typePersonal"
  | "calendar.typeActivity"
  | "calendar.typeCourse"
  | "calendar.typeDeadline"
  | "calendar.typeExam"
  | "calendar.typeHoliday"
  | "calendar.typeSpecial"
> = {
  personal: "calendar.typePersonal",
  activity: "calendar.typeActivity",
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
  const rawEventsRef = useRef<Map<string, CalendarEvent>>(new Map());
  const requestId = useRef(0);
  const viewRef = useRef<HTMLDivElement>(null);
  const [eventsError, setEventsError] = useState<string | null>(null);
  const [eventDialogOpen, setEventDialogOpen] = useState(false);
  const [editingEvent, setEditingEvent] = useState<CalendarEvent | null>(null);
  const [newEventDate, setNewEventDate] = useState<Date | undefined>();

  useEffect(() => {
    if (view === "day") return;
    viewRef.current?.scrollTo({ top: 0 });
  }, [view, weekStart, monthCursor, agendaDate]);

  useEffect(() => {
    if (view !== "day") return;
    const container = viewRef.current;
    if (!container) return;
    const frame = window.requestAnimationFrame(() => {
      if (!isSameDay(dayCursor, new Date())) {
        container.scrollTo({ top: 0 });
        return;
      }
      const now = new Date();
      const minutes = now.getHours() * 60 + now.getMinutes();
      const rangeStart = calendarRange.startHour * 60;
      const rangeEnd = calendarRange.endHour * 60;
      const maxScroll = Math.max(0, container.scrollHeight - container.clientHeight);
      let top: number;
      if (minutes < rangeStart) {
        top = 0;
      } else if (minutes > rangeEnd) {
        top = maxScroll;
      } else {
        top = ((minutes - rangeStart) / 60) * 64 - container.clientHeight / 2;
      }
      container.scrollTo({ top: Math.max(0, Math.min(top, maxScroll)), behavior: "auto" });
    });
    return () => window.cancelAnimationFrame(frame);
  }, [view, dayCursor, calendarRange.startHour, calendarRange.endHour]);

  useEffect(() => {
    if (!widgetDate) return;
    setDayCursor(widgetDate);
    setWeekStart(startOfWeek(widgetDate));
    setMonthCursor(startOfMonth(widgetDate));
    setAgendaDate(widgetDate);
    setView("agenda");
    onWidgetDateHandled();
  }, [widgetDate, onWidgetDateHandled]);

  const semester = useMemo(() => resolveActiveSemester(dashboard), [dashboard]);
  const semesterRef = useRef(semester);
  semesterRef.current = semester;
  const semesterId = semester?.id ?? null;
  const semesterStartDate = semester?.startDate ?? null;
  const semesterEndDate = semester?.endDate ?? null;
  const semesterUpdatedAt = semester?.updatedAt ?? null;
  const eventsCount = dashboard?.counts.events ?? 0;
  const deadlinesCount = dashboard?.counts.deadlines ?? 0;

  const loadEvents = useCallback(async () => {
    const request = ++requestId.current;
    const activeSemester = semesterRef.current;
    setEventsError(null);
    try {
      const [localEvents, canvasDeadlines, courses, scheduleExceptions, semesterDates] =
        activeSemester?.id
          ? await Promise.all([
              api.listEvents(activeSemester.id),
              api.listCanvasDeadlines(false),
              api.listCourses(activeSemester.id),
              api.listScheduleExceptions(activeSemester.id),
              api.listSemesterDates(activeSemester.id),
            ])
          : await Promise.all([
              api.listEvents(null),
              api.listCanvasDeadlines(false),
              Promise.resolve([]),
              Promise.resolve([]),
              Promise.resolve([]),
            ]);
      const rawMap = new Map<string, CalendarEvent>();
      for (const item of localEvents) rawMap.set(item.id, item);
      const expandedLocal = expandRecurringEvents(
        localEvents,
        activeSemester ?? null,
        semesterDates,
      );
      const canvasEvents = canvasDeadlines
        .map(canvasDeadlineToCalendarEvent)
        .filter((event): event is CalendarEvent => event !== null);
      const courseEvents = activeSemester
        ? courseSessionsToCalendarEvents(
            courses,
            activeSemester,
            scheduleExceptions,
            semesterDates,
          )
        : [];
      const academicEvents = activeSemester ? semesterDatesToCalendarEvents(semesterDates) : [];
      if (request === requestId.current) {
        rawEventsRef.current = rawMap;
        setEvents([...expandedLocal, ...canvasEvents, ...courseEvents, ...academicEvents]);
      }
    } catch (cause) {
      if (request === requestId.current) setEventsError(errorMessage(cause));
    }
  }, [semesterId, semesterStartDate, semesterEndDate, semesterUpdatedAt, eventsCount, deadlinesCount]);

  useEffect(() => {
    void loadEvents();
    return () => { requestId.current++; };
  }, [loadEvents]);

  useEffect(() => {
    let disposed = false;
    const stops: Array<() => void> = [];
    for (const eventName of ["workspace-data-updated", "schedule-synced", "canvas-feed-synced"]) {
      void listen(eventName, () => {
        if (!disposed) void loadEvents();
      })
        .then((stop) => {
          if (disposed) stop();
          else stops.push(stop);
        })
        .catch(() => {});
    }
    return () => {
      disposed = true;
      for (const stop of stops) stop();
    };
  }, [loadEvents]);

  const nextUp = useMemo(() => {
    const now = Date.now();
    let best: CalendarEvent | null = null;
    let bestStart = Number.POSITIVE_INFINITY;
    for (const event of events) {
      if (event.completed) continue;
      const start = parseEventDate(event.startAt).getTime();
      if (!Number.isFinite(start)) continue;
      const rawEnd = parseEventDate(event.endAt).getTime();
      const end = event.allDay ? rawEnd + 86_400_000 - 1 : rawEnd;
      if (end >= now && start < bestStart) {
        best = event;
        bestStart = start;
      }
    }
    return best;
  }, [events]);
  const nextUpTime = nextUp
    ? nextUp.allDay
      ? t("calendar.allDay")
      : formatDateTimeShort(parseEventDate(nextUp.startAt), locale)
    : "";
  const weekLabel = `${formatMonthDay(weekStart, locale)} – ${formatMonthDay(addDays(weekStart, 6), locale)}`;
  const monthLabel = formatMonthYear(monthCursor, locale);

  const headerTitle =
    view === "day"
      ? formatDayHeading(dayCursor, locale)
      : view === "month"
        ? monthLabel
        : view === "agenda"
          ? agendaDate
            ? formatDayHeading(agendaDate, locale)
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
    let dayTarget = current;
    if (next === "day") {
      const now = new Date();
      if (view === "week" && now >= weekStart && now < addDays(weekStart, 7)) {
        dayTarget = now;
      } else if (
        view === "month" &&
        now.getFullYear() === monthCursor.getFullYear() &&
        now.getMonth() === monthCursor.getMonth()
      ) {
        dayTarget = now;
      }
    }
    setWeekStart(startOfWeek(dayTarget));
    setDayCursor(dayTarget);
    setMonthCursor(startOfMonth(dayTarget));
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
    const target = event.parentEventId ? (rawEventsRef.current.get(event.parentEventId) ?? event) : event;
    setEditingEvent(target);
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
        await api.setEventCompleted(event.parentEventId ?? event.id, !event.completed);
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
      await api.deleteEvent(event.parentEventId ?? event.id);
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
              <button className="btn btn--tonal btn--compact today-button" type="button" onClick={goToday}>
                <span className="today-full">{t("calendar.today")}</span>
                <span className="today-short">{t("calendar.todayShort")}</span>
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
              onClick={() => openEventFor(
                view === "day"
                  ? dayCursor
                  : view === "month"
                    ? monthCursor
                    : view === "agenda"
                      ? agendaDate ?? undefined
                      : weekStart,
              )}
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

        <div className="calendar-view" ref={viewRef}>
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
