import { useMemo, useState } from "react";
import { Icon } from "../components/Icon";
import { EmptyState } from "../components/EmptyState";
import { WeekCalendar } from "../calendar/WeekCalendar";
import { addDays, formatMonthDay, startOfWeek } from "../calendar/date";
import { usePreferences } from "../i18n";
import type { CalendarEvent, DashboardState } from "../types";

type CalendarView = "day" | "week" | "month" | "agenda";

interface CalendarPageProps {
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

function formatEventDate(event: CalendarEvent, locale: string): string {
  return new Intl.DateTimeFormat(locale, {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(new Date(event.startAt));
}

export function CalendarPage({
  dashboard,
  loading,
  error,
  onRetry,
  onCreateSemester,
  onAddCourse,
  onOpenSemesters,
}: CalendarPageProps) {
  const { language, t } = usePreferences();
  const locale = language === "zh" ? "zh-CN" : "en-US";
  const [weekStart, setWeekStart] = useState(() => startOfWeek(new Date()));
  const [view, setView] = useState<CalendarView>("week");

  const semester = useMemo(() => {
    if (!dashboard) return null;
    return (
      dashboard.semesters.find((item) => item.id === dashboard.activeSemesterId) ??
      dashboard.semesters[0] ??
      null
    );
  }, [dashboard]);

  const counts = dashboard?.counts;
  const weekLabel = `${formatMonthDay(weekStart, locale)} – ${formatMonthDay(addDays(weekStart, 6), locale)}`;
  const yearLabel = weekStart.getFullYear();

  return (
    <div className="calendar-layout">
      <section className="calendar-main">
        <div className="calendar-toolbar">
          <div className="calendar-toolbar__date">
            <div className="date-nav">
              <button
                className="icon-button icon-button--small"
                type="button"
                aria-label={t("calendar.previous")}
                onClick={() => setWeekStart((current) => addDays(current, -7))}
              >
                <Icon name="chevron-left" size={18} />
              </button>
              <button className="btn btn--tonal btn--compact" type="button" onClick={() => setWeekStart(startOfWeek(new Date()))}>
                {t("calendar.today")}
              </button>
              <button
                className="icon-button icon-button--small"
                type="button"
                aria-label={t("calendar.next")}
                onClick={() => setWeekStart((current) => addDays(current, 7))}
              >
                <Icon name="chevron-right" size={18} />
              </button>
            </div>
            <div>
              <h2>{weekLabel}</h2>
              <p>{yearLabel}</p>
            </div>
          </div>

          <div className="view-switch" role="tablist" aria-label={t("calendar.title")}>
            {views.map((item) => (
              <button
                key={item.id}
                type="button"
                role="tab"
                aria-selected={view === item.id}
                className={`view-switch__item${view === item.id ? " is-active" : ""}`}
                onClick={() => setView(item.id)}
              >
                {t(item.labelKey)}
              </button>
            ))}
          </div>
        </div>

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
            events={dashboard?.upcomingEvents ?? []}
            hasSemester={Boolean(semester)}
            onCreateSemester={onCreateSemester}
            onAddCourse={onAddCourse}
          />
        ) : view === "agenda" ? (
          <AgendaPreview events={dashboard?.upcomingEvents ?? []} locale={locale} />
        ) : (
          <div className="view-placeholder">
            <EmptyState
              icon={view === "month" ? "calendar" : "clock"}
              title={`${t(view === "month" ? "calendar.month" : "calendar.day")} · ${t("common.comingSoon")}`}
              description={t("calendar.noClassesHint")}
              actionLabel={semester ? t("calendar.addCourse") : t("calendar.createSemester")}
              onAction={semester ? onAddCourse : onCreateSemester}
            />
          </div>
        )}

        {loading && !dashboard && (
          <div className="inline-loading" role="status">
            <span className="spinner" />
            {t("common.loading")}
          </div>
        )}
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
          <button className="btn btn--filled btn--full" type="button" onClick={semester ? onOpenSemesters : onCreateSemester}>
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

function AgendaPreview({ events, locale }: { events: CalendarEvent[]; locale: string }) {
  const { t } = usePreferences();
  if (events.length === 0) {
    return (
      <div className="view-placeholder">
        <EmptyState icon="calendar" title={t("calendar.noUpcoming")} description={t("calendar.noClassesHint")} />
      </div>
    );
  }
  return (
    <div className="agenda-preview">
      {events.map((event) => (
        <article key={event.id} className="agenda-row">
          <span className={`event-dot event-dot--${event.eventType}`} />
          <div>
            <h3 className={event.completed ? "is-completed" : undefined}>{event.title}</h3>
            <p>{formatEventDate(event, locale)}</p>
          </div>
          {event.location && (
            <span className="agenda-location">
              <Icon name="pin" size={15} />
              {event.location}
            </span>
          )}
        </article>
      ))}
    </div>
  );
}
