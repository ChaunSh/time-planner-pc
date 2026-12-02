import { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { ActivityDialog } from "../components/ActivityDialog";
import { EmptyState } from "../components/EmptyState";
import { Icon } from "../components/Icon";
import { formatMonthDayWeekday, formatTime, parseEventDate, resolveActiveSemester } from "../calendar/date";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import type { CalendarEvent, DashboardState } from "../types";

type ActivityFilter = "all" | "recurring" | "once";

interface ActivitiesPageProps {
  dashboard: DashboardState | null;
  onRefresh: () => Promise<void>;
}

export function ActivitiesPage({ dashboard, onRefresh }: ActivitiesPageProps) {
  const { language, t } = usePreferences();
  const locale = language === "zh" ? "zh-CN" : "en-US";
  const semester = useMemo(() => resolveActiveSemester(dashboard), [dashboard]);

  const [activities, setActivities] = useState<CalendarEvent[]>([]);
  const [filter, setFilter] = useState<ActivityFilter>("all");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [dialogOpen, setDialogOpen] = useState(false);
  const [editing, setEditing] = useState<CalendarEvent | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);

  const loadActivities = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const allEvents = await api.listEvents(semester?.id ?? null);
      setActivities(allEvents.filter((item) => item.eventType === "activity"));
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setLoading(false);
    }
  }, [semester?.id]);

  useEffect(() => {
    void loadActivities();
  }, [loadActivities]);

  useEffect(() => {
    let disposed = false;
    const stops: Array<() => void> = [];
    for (const eventName of ["workspace-data-updated", "schedule-synced"]) {
      void listen(eventName, () => {
        if (!disposed) void loadActivities();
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
  }, [loadActivities]);

  const filtered = useMemo(() => {
    return activities.filter((item) => {
      const isRecurring =
        item.repeatPattern === "weekly" ||
        item.repeatPattern === "odd" ||
        item.repeatPattern === "even";
      if (filter === "recurring") return isRecurring;
      if (filter === "once") return !isRecurring;
      return true;
    });
  }, [activities, filter]);

  const repeatLabel = (pattern: string | null | undefined) => {
    if (pattern === "weekly") return t("activities.repeatWeekly");
    if (pattern === "odd") return t("activities.repeatOdd");
    if (pattern === "even") return t("activities.repeatEven");
    return t("activities.repeatNone");
  };

  const formatRange = (item: CalendarEvent) => {
    const start = parseEventDate(item.startAt);
    const end = parseEventDate(item.endAt);
    if (Number.isNaN(start.getTime())) return item.startAt;
    if (item.allDay) {
      return `${formatMonthDayWeekday(start, locale)} · ${t("calendar.allDay")}`;
    }
    return `${formatMonthDayWeekday(start, locale)} · ${formatTime(start, locale)}–${formatTime(end, locale)}`;
  };

  const handleSaved = async () => {
    setNotice(t("activities.saved"));
    await loadActivities();
    await onRefresh();
  };

  const handleDelete = async (item: CalendarEvent) => {
    if (!window.confirm(t("activities.deleteConfirm"))) return;
    setBusyId(item.id);
    setError(null);
    try {
      await api.deleteEvent(item.id);
      setNotice(t("activities.deleted"));
      await loadActivities();
      await onRefresh();
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusyId(null);
    }
  };

  return (
    <section className="page-section courses-page">
      <div className="section-toolbar section-toolbar--compact">
        <div className="activities-toolbar-left">
          <p className="section-context">{t("activities.count", { count: activities.length })}</p>
          <div className="ai-filter-row">
            {(["all", "recurring", "once"] as const).map((key) => (
              <button
                key={key}
                type="button"
                className={`ai-filter-chip${filter === key ? " is-active" : ""}`}
                onClick={() => setFilter(key)}
                aria-pressed={filter === key}
              >
                {t(
                  key === "all"
                    ? "activities.filterAll"
                    : key === "recurring"
                      ? "activities.filterRecurring"
                      : "activities.filterOnce",
                )}
              </button>
            ))}
          </div>
        </div>
        <div className="section-toolbar__actions">
          <button
            className="btn btn--filled"
            type="button"
            onClick={() => {
              setEditing(null);
              setDialogOpen(true);
            }}
          >
            <Icon name="plus" size={18} />
            {t("activities.add")}
          </button>
        </div>
      </div>

      <div className="courses-scroll">
        {notice && (
          <div className="course-notice" role="status">
            <Icon name="check" size={18} />
            <span>{notice}</span>
            <button
              type="button"
              className="icon-button icon-button--small"
              onClick={() => setNotice(null)}
              aria-label={t("common.close")}
            >
              <Icon name="close" size={15} />
            </button>
          </div>
        )}

        {error && (
          <div className="banner banner--error" role="alert">
            <span>{error}</span>
            <button
              className="btn btn--text btn--compact"
              type="button"
              onClick={() => void loadActivities()}
            >
              {t("common.retry")}
            </button>
          </div>
        )}

        {loading && activities.length === 0 ? (
          <div className="inline-loading" role="status">
            <span className="spinner" />
            {t("common.loading")}
          </div>
        ) : filtered.length === 0 ? (
          <EmptyState
            icon="flag"
            title={t("activities.emptyTitle")}
            description={t("activities.emptyHint")}
            actionLabel={t("activities.add")}
            onAction={() => {
              setEditing(null);
              setDialogOpen(true);
            }}
          />
        ) : (
          <div className="courses-grid">
            {filtered.map((item) => {
              const recurring =
                item.repeatPattern === "weekly" ||
                item.repeatPattern === "odd" ||
                item.repeatPattern === "even";
              return (
                <article
                  key={item.id}
                  className="course-card"
                  style={{ "--course-color": "var(--secondary)" } as React.CSSProperties}
                >
                  <span className="course-card__accent" aria-hidden="true" />
                  <div className="course-card__head">
                    <div>
                      <span className="course-code">{t("calendar.typeActivity")}</span>
                      <h3>{item.title}</h3>
                    </div>
                    <span className={`status-badge${recurring ? " status-badge--primary" : ""}`}>
                      {repeatLabel(item.repeatPattern)}
                    </span>
                  </div>
                  <div className="course-sessions">
                    <div className="course-session">
                      <Icon name="clock" size={13} />
                      <span className="course-session__time">{formatRange(item)}</span>
                    </div>
                    {item.location && (
                      <div className="course-session">
                        <Icon name="pin" size={13} />
                        <span className="course-session__room">{item.location}</span>
                      </div>
                    )}
                    {recurring && item.repeatUntil && (
                      <div className="course-session">
                        <Icon name="calendar" size={13} />
                        <span className="course-session__room">
                          {t("activities.repeatUntil")}: {item.repeatUntil}
                        </span>
                      </div>
                    )}
                  </div>
                  {item.description && <p className="course-card__notes">{item.description}</p>}
                  <div className="course-card__actions">
                    <button
                      type="button"
                      className="btn btn--text btn--compact"
                      disabled={busyId === item.id}
                      onClick={() => {
                        setEditing(item);
                        setDialogOpen(true);
                      }}
                    >
                      <Icon name="edit" size={15} />
                      {t("courses.editCourse")}
                    </button>
                    <button
                      type="button"
                      className="btn btn--text btn--compact course-card__delete"
                      disabled={busyId === item.id}
                      onClick={() => void handleDelete(item)}
                    >
                      <Icon name="trash" size={15} />
                      {t("courses.deleteCourse")}
                    </button>
                  </div>
                </article>
              );
            })}
          </div>
        )}
      </div>

      <ActivityDialog
        open={dialogOpen}
        semesterId={semester?.id ?? null}
        activity={editing}
        onClose={() => {
          setDialogOpen(false);
          setEditing(null);
        }}
        onSaved={() => void handleSaved()}
      />
    </section>
  );
}
