import { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Icon } from "../components/Icon";
import { EmptyState } from "../components/EmptyState";
import { CanvasImportDialog } from "../components/CanvasImportDialog";
import { CanvasDeadlineDialog } from "../components/CanvasDeadlineDialog";
import { PlatformCanvasFeed } from "@platform";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import type { CanvasDeadline, CanvasImportSummary } from "../types";

interface CanvasPageProps {
  onRefresh: () => Promise<void>;
}

function formatDeadlineTime(value: string | null | undefined, allDay: boolean, locale: string): string {
  if (!value) return "—";
  const date = new Date(allDay ? `${value}T00:00:00` : value);
  if (Number.isNaN(date.getTime())) return value;
  return new Intl.DateTimeFormat(locale, {
    month: "short",
    day: "numeric",
    ...(allDay ? {} : { hour: "2-digit", minute: "2-digit", hour12: false }),
  }).format(date);
}

function effectiveDue(deadline: CanvasDeadline): string | null {
  return deadline.dueOverrideAt ?? deadline.dueAt ?? null;
}

export function CanvasPage({ onRefresh }: CanvasPageProps) {
  const { language, t } = usePreferences();
  const locale = language === "zh" ? "zh-CN" : "en-US";
  const [deadlines, setDeadlines] = useState<CanvasDeadline[]>([]);
  const [showCancelled, setShowCancelled] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [dialogOpen, setDialogOpen] = useState(false);
  const [editingDeadline, setEditingDeadline] = useState<CanvasDeadline | null>(null);

  const loadDeadlines = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      setDeadlines(await api.listCanvasDeadlines(showCancelled));
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setLoading(false);
    }
  }, [showCancelled]);

  useEffect(() => {
    void loadDeadlines();
  }, [loadDeadlines]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void listen("canvas-feed-synced", () => {
      void loadDeadlines();
      void onRefresh();
    }).then((stop) => {
      unlisten = stop;
    });
    return () => {
      unlisten?.();
    };
  }, [loadDeadlines, onRefresh]);

  const stats = useMemo(() => {
    const active = deadlines.filter((deadline) => !deadline.cancelled);
    return {
      total: active.length,
      submitted: active.filter((deadline) => deadline.submissionStatus === "submitted").length,
      pending: active.filter((deadline) => deadline.submissionStatus !== "submitted").length,
    };
  }, [deadlines]);

  const handleImported = async (summary: CanvasImportSummary) => {
    setNotice(t("canvas.imported", { inserted: summary.inserted, updated: summary.updated }));
    await loadDeadlines();
    await onRefresh();
  };

  const handleFeedSynced = async () => {
    await loadDeadlines();
    await onRefresh();
  };

  const toggleSubmission = async (deadline: CanvasDeadline) => {
    try {
      await api.setCanvasSubmission(deadline.id, deadline.submissionStatus !== "submitted");
      await loadDeadlines();
    } catch (cause) {
      setError(errorMessage(cause));
    }
  };

  return (
    <section className="page-section">
      <div className="section-toolbar section-toolbar--compact">
        <p className="section-context">
          {t("canvas.eventsCount", { count: stats.total })} · {stats.submitted} {t("canvas.submitted")} ·{" "}
          {stats.pending} {t("canvas.notSubmitted")}
        </p>
        <div className="section-toolbar__actions">
          <label className="toggle-label">
            <input
              type="checkbox"
              checked={showCancelled}
              onChange={(event) => setShowCancelled(event.target.checked)}
            />
            {t("canvas.showCancelled")}
          </label>
          <button className="btn btn--tonal" type="button" onClick={() => setDialogOpen(true)}>
            <Icon name="clock" size={17} />
            {t("canvas.importIcs")}
          </button>
        </div>
      </div>

      <PlatformCanvasFeed onSynced={() => void handleFeedSynced()} />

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
          <span>{t("canvas.loadError")}</span>
          <code>{error}</code>
          <button className="btn btn--text btn--compact" type="button" onClick={() => void loadDeadlines()}>
            {t("common.retry")}
          </button>
        </div>
      )}

      {loading && deadlines.length === 0 ? (
        <div className="inline-loading" role="status">
          <span className="spinner" />
          {t("common.loading")}
        </div>
      ) : deadlines.length === 0 ? (
        <EmptyState
          icon="clock"
          title={t("canvas.noDeadlines")}
          description={t("canvas.noDeadlinesHint")}
          actionLabel={t("canvas.importIcs")}
          onAction={() => setDialogOpen(true)}
        />
      ) : (
        <div className="deadline-list">
          {deadlines.map((deadline) => {
            const submitted = deadline.submissionStatus === "submitted";
            return (
              <article
                key={deadline.id}
                className={`deadline-card${submitted ? " is-completed" : ""}${deadline.cancelled ? " is-cancelled" : ""}`}
              >
                <button
                  type="button"
                  className={`agenda-check${submitted ? " is-checked" : ""}`}
                  onClick={() => void toggleSubmission(deadline)}
                  aria-label={submitted ? t("canvas.markNotSubmitted") : t("canvas.markSubmitted")}
                  aria-pressed={submitted}
                >
                  {submitted && <Icon name="check" size={13} />}
                </button>
                <div className="deadline-card__copy">
                  <div className="deadline-card__top">
                    <span className="course-code">{deadline.courseName ?? "Canvas"}</span>
                    {deadline.cancelled && (
                      <span className="status-badge status-badge--error">{t("canvas.cancelled")}</span>
                    )}
                    <span className={`status-badge${submitted ? " status-badge--primary" : ""}`}>
                      {submitted ? t("canvas.submitted") : t("canvas.notSubmitted")}
                    </span>
                  </div>
                  <h3>{deadline.title}</h3>
                  <p>
                    {t("canvas.due")}: {formatDeadlineTime(effectiveDue(deadline), deadline.allDay, locale)}
                    {deadline.dueOverrideAt ? ` · ${t("canvas.dueOverridden")}` : ""}
                    {deadline.allDay ? ` · ${t("canvas.allDay")}` : ""}
                    {deadline.timezone ? ` · ${deadline.timezone}` : ""}
                  </p>
                  {deadline.plannedAt && (
                    <p className="deadline-plan">
                      <Icon name="sparkles" size={13} />
                      {t("canvas.plannedFor")}: {formatDeadlineTime(deadline.plannedAt, false, locale)}
                    </p>
                  )}
                  {deadline.description && <p className="deadline-description">{deadline.description}</p>}
                </div>
                <button
                  type="button"
                  className="icon-button icon-button--small"
                  onClick={() => setEditingDeadline(deadline)}
                  aria-label={t("canvas.editTimes")}
                  title={t("canvas.editTimes")}
                >
                  <Icon name="clock" size={16} />
                </button>
              </article>
            );
          })}
        </div>
      )}

      <CanvasImportDialog
        open={dialogOpen}
        onClose={() => setDialogOpen(false)}
        onImported={(summary) => void handleImported(summary)}
      />
      <CanvasDeadlineDialog
        open={editingDeadline !== null}
        deadline={editingDeadline}
        onClose={() => setEditingDeadline(null)}
        onSaved={async () => {
          await loadDeadlines();
          await onRefresh();
        }}
      />
    </section>
  );
}
