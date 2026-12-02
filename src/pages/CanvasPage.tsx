import { useCallback, useEffect, useMemo, useState, type FormEvent } from "react";
import { listen } from "@tauri-apps/api/event";
import { Icon } from "../components/Icon";
import { EmptyState } from "../components/EmptyState";
import { M3DateTimePicker } from "../components/M3DateTimePicker";
import { M3Switch } from "../components/M3Switch";
import { PlatformWidgetTodoPin, platformOpenExternalUrl } from "@platform";
import { formatDeadlineTime } from "../calendar/date";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import type { CanvasDeadline } from "../types";

interface CanvasPageProps {
  onRefresh: () => Promise<void>;
  onOpenCanvasSettings?: () => void;
}

type TodoFilter = "all" | "due" | "missed" | "done" | "removed";
type TodoSort = "due" | "planned";
type TodoBucket = "due" | "missed" | "done" | "removed";

function effectiveDue(deadline: CanvasDeadline): string | null {
  return deadline.dueOverrideAt ?? deadline.dueAt ?? null;
}

function parseInstantMs(value: string | null | undefined, allDay = false): number | null {
  if (!value) return null;
  const raw = allDay && /^\d{4}-\d{2}-\d{2}$/.test(value) ? `${value}T23:59:59` : value;
  const ms = new Date(raw).getTime();
  return Number.isNaN(ms) ? null : ms;
}

function classifyTodo(item: CanvasDeadline, nowMs: number): TodoBucket {
  if (item.removed || item.cancelled) return "removed";
  if (item.submissionStatus === "submitted") return "done";
  const dueMs = parseInstantMs(effectiveDue(item), item.allDay && !item.dueOverrideAt);
  if (dueMs !== null && dueMs < nowMs) return "missed";
  return "due";
}

function pad2(value: number): string {
  return String(value).padStart(2, "0");
}

function toLocalInputValue(value: string | null | undefined): string {
  if (!value) return "";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return "";
  return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())}T${pad2(date.getHours())}:${pad2(date.getMinutes())}`;
}

function toLocalIso(value: string): string | null {
  const trimmed = value.trim();
  if (!trimmed) return null;
  const date = new Date(trimmed);
  if (Number.isNaN(date.getTime())) return null;
  const offset = -date.getTimezoneOffset();
  const sign = offset >= 0 ? "+" : "-";
  const abs = Math.abs(offset);
  return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())}T${pad2(date.getHours())}:${pad2(date.getMinutes())}:00${sign}${pad2(Math.floor(abs / 60))}:${pad2(abs % 60)}`;
}

interface TodoCardProps {
  deadline: CanvasDeadline;
  bucket: TodoBucket;
  locale: string;
  onToggleSubmission: (deadline: CanvasDeadline) => Promise<void>;
  onRemove: (deadline: CanvasDeadline) => Promise<void>;
  onRestore: (deadline: CanvasDeadline) => Promise<void>;
  onDeleteForever: (deadline: CanvasDeadline) => Promise<void>;
  onSaved: () => Promise<void>;
}

function TodoCard({
  deadline,
  bucket,
  locale,
  onToggleSubmission,
  onRemove,
  onRestore,
  onDeleteForever,
  onSaved,
}: TodoCardProps) {
  const { t } = usePreferences();
  const submitted = deadline.submissionStatus === "submitted";
  const isRemoved = bucket === "removed";
  const isManual = Boolean(deadline.isManual || deadline.canvasUid.startsWith("manual:"));

  const storedOverrideInput = useMemo(() => toLocalInputValue(deadline.dueOverrideAt), [deadline.dueOverrideAt]);
  const feedDueInput = useMemo(() => toLocalInputValue(deadline.dueAt), [deadline.dueAt]);
  const storedPlannedInput = useMemo(() => toLocalInputValue(deadline.plannedAt), [deadline.plannedAt]);

  const [dueOverridden, setDueOverridden] = useState(Boolean(deadline.dueOverrideAt));
  const [dueInput, setDueInput] = useState(storedOverrideInput || feedDueInput);
  const [plannedInput, setPlannedInput] = useState(storedPlannedInput);
  const [saving, setSaving] = useState(false);
  const [inlineError, setInlineError] = useState<string | null>(null);
  const [savedFlash, setSavedFlash] = useState(false);

  useEffect(() => {
    setDueOverridden(Boolean(deadline.dueOverrideAt));
    setDueInput(storedOverrideInput || feedDueInput);
    setPlannedInput(storedPlannedInput);
    setInlineError(null);
  }, [deadline.id, deadline.dueOverrideAt, storedOverrideInput, feedDueInput, storedPlannedInput]);

  const nextOverrideValue = dueOverridden ? dueInput.trim() : "";
  const prevOverrideValue = deadline.dueOverrideAt ? storedOverrideInput : "";
  const dirty = nextOverrideValue !== prevOverrideValue || plannedInput.trim() !== storedPlannedInput;

  const effectivePreview = useMemo(() => {
    if (dueOverridden) {
      return toLocalIso(dueInput);
    }
    return deadline.dueAt ?? null;
  }, [dueOverridden, dueInput, deadline.dueAt]);

  const plannedPreview = useMemo(() => toLocalIso(plannedInput), [plannedInput]);

  const validationError = useMemo(() => {
    if (dueOverridden && !effectivePreview) {
      return t("canvas.invalidRealTime");
    }
    if (plannedInput.trim() && !plannedPreview) {
      return t("canvas.invalidRealTime");
    }
    if (plannedPreview && !effectivePreview) {
      return t("canvas.planningNeedsDeadline");
    }
    if (plannedPreview && effectivePreview && new Date(plannedPreview) >= new Date(effectivePreview)) {
      return t("canvas.planningBeforeDeadline");
    }
    return null;
  }, [dueOverridden, effectivePreview, plannedInput, plannedPreview, t]);

  const resetDraft = () => {
    setDueOverridden(Boolean(deadline.dueOverrideAt));
    setDueInput(storedOverrideInput || feedDueInput);
    setPlannedInput(storedPlannedInput);
    setInlineError(null);
  };

  const saveTimes = async () => {
    if (validationError) {
      setInlineError(validationError);
      return;
    }
    setSaving(true);
    setInlineError(null);
    try {
      await api.setCanvasDeadlineTimes(
        deadline.id,
        dueOverridden ? effectivePreview : null,
        plannedPreview,
      );
      await onSaved();
      setSavedFlash(true);
      window.setTimeout(() => setSavedFlash(false), 1800);
    } catch (cause) {
      setInlineError(errorMessage(cause));
    } finally {
      setSaving(false);
    }
  };

  const statusBadgeClass =
    bucket === "done"
      ? "status-badge status-badge--primary"
      : bucket === "missed"
        ? "status-badge status-badge--error"
        : bucket === "removed"
          ? "status-badge"
          : "status-badge status-badge--tertiary";

  const statusLabel =
    bucket === "done"
      ? t("todo.summaryDone")
      : bucket === "missed"
        ? t("todo.summaryMissed")
        : bucket === "removed"
          ? t("todo.summaryRemoved")
          : t("todo.summaryDue");

  return (
    <article
      className={`deadline-card${submitted && !isRemoved ? " is-completed" : ""}${isRemoved ? " is-cancelled" : ""}${bucket === "missed" ? " is-missed" : ""}`}
    >
      {!isRemoved && (
        <button
          type="button"
          className={`agenda-check${submitted ? " is-checked" : ""}`}
          onClick={() => void onToggleSubmission(deadline)}
          aria-label={submitted ? t("canvas.markNotSubmitted") : t("canvas.markSubmitted")}
          aria-pressed={submitted}
        >
          {submitted && <Icon name="check" size={13} />}
        </button>
      )}

      <div className="deadline-card__copy">
        <div className="deadline-card__head-row">
          <div className="deadline-card__top">
            <span className="course-code">
              {deadline.courseName || (isManual ? t("todo.sourcePersonal") : t("todo.sourceCanvas"))}
            </span>
            <span className="status-badge">
              {isManual ? t("todo.sourcePersonal") : t("todo.sourceCanvas")}
            </span>
            <span className={statusBadgeClass}>{statusLabel}</span>
            {deadline.autoCompleted && submitted && !isRemoved && (
              <span className="status-badge status-badge--primary">{t("todo.autoCompletedBadge")}</span>
            )}
            {deadline.dueOverrideAt && !isRemoved && (
              <span className="status-badge status-badge--tertiary">{t("canvas.dueOverridden")}</span>
            )}
            {savedFlash && (
              <span className="status-badge status-badge--primary">{t("canvas.inlineSaved")}</span>
            )}
          </div>

          <div className="deadline-card__actions">
            {deadline.url && (
              <button
                type="button"
                className="btn btn--tonal btn--compact deadline-open-url-btn"
                onClick={() => void platformOpenExternalUrl(deadline.url!)}
                aria-label={t("canvas.openUrl")}
                title={deadline.url}
              >
                <Icon name="external-link" size={13} />
                {t("canvas.openUrl")}
              </button>
            )}
            {isRemoved ? (
              <>
                <button
                  type="button"
                  className="btn btn--tonal btn--compact"
                  onClick={() => void onRestore(deadline)}
                >
                  <Icon name="undo" size={14} />
                  {t("todo.restore")}
                </button>
                {isManual && (
                  <button
                    type="button"
                    className="btn btn--text btn--compact"
                    onClick={() => void onDeleteForever(deadline)}
                  >
                    <Icon name="trash" size={14} />
                    {t("todo.deleteForever")}
                  </button>
                )}
              </>
            ) : (
              <>
                <PlatformWidgetTodoPin todoId={deadline.id} />
                <button
                  type="button"
                  className="icon-button icon-button--small deadline-remove-btn"
                  onClick={() => void onRemove(deadline)}
                  aria-label={t("todo.remove")}
                  title={t("todo.remove")}
                >
                  <Icon name="trash" size={15} />
                </button>
              </>
            )}
          </div>
        </div>

        <h3>{deadline.title}</h3>

        <p className="deadline-card__meta">
          <span>
            {t("canvas.due")}: {formatDeadlineTime(effectiveDue(deadline), deadline.allDay, locale)}
          </span>
          {deadline.plannedAt && (
            <span className="deadline-card__planned-chip">
              · {t("canvas.plannedFor")}: {formatDeadlineTime(deadline.plannedAt, false, locale)}
            </span>
          )}
          {deadline.dueOverrideAt && deadline.dueAt && (
            <span>· Canvas: {formatDeadlineTime(deadline.dueAt, deadline.allDay, locale)}</span>
          )}
          {deadline.allDay && <span>· {t("canvas.allDay")}</span>}
        </p>

        {deadline.description && <p className="deadline-description">{deadline.description}</p>}

        {!isRemoved && (
          <>
            <div className="deadline-inline-editor">
              <label className="deadline-inline-field">
                <span>
                  <Icon name="clock" size={12} />
                  {t("canvas.realDue")}
                </span>
                <div className="deadline-inline-field__control">
                  <M3DateTimePicker
                    mode="datetime-local"
                    compact
                    value={dueInput}
                    disabled={saving}
                    aria-label={t("canvas.realDue")}
                    onChange={(next) => {
                      setDueInput(next);
                      setDueOverridden(Boolean(next) && next !== feedDueInput);
                      setInlineError(null);
                    }}
                  />
                  {dueOverridden && deadline.dueAt && (
                    <button
                      type="button"
                      className="deadline-inline-chip"
                      disabled={saving}
                      onClick={() => {
                        setDueOverridden(false);
                        setDueInput(feedDueInput);
                        setInlineError(null);
                      }}
                    >
                      {t("canvas.resetToFeed")}
                    </button>
                  )}
                </div>
              </label>

              <label className="deadline-inline-field">
                <span>
                  <Icon name="sparkles" size={12} />
                  {t("canvas.plannedTime")}
                </span>
                <div className="deadline-inline-field__control">
                  <M3DateTimePicker
                    mode="datetime-local"
                    compact
                    value={plannedInput}
                    disabled={saving}
                    aria-label={t("canvas.plannedTime")}
                    onChange={(next) => {
                      setPlannedInput(next);
                      setInlineError(null);
                    }}
                  />
                  {plannedInput && (
                    <button
                      type="button"
                      className="deadline-inline-chip"
                      disabled={saving}
                      onClick={() => {
                        setPlannedInput("");
                        setInlineError(null);
                      }}
                    >
                      {t("canvas.clearPlanned")}
                    </button>
                  )}
                </div>
              </label>

              {dirty && (
                <div className="deadline-inline-actions">
                  <button
                    type="button"
                    className="btn btn--text btn--compact"
                    disabled={saving}
                    onClick={resetDraft}
                  >
                    {t("common.cancel")}
                  </button>
                  <button
                    type="button"
                    className="btn btn--filled btn--compact"
                    disabled={saving || Boolean(validationError)}
                    onClick={() => void saveTimes()}
                  >
                    {t("common.save")}
                  </button>
                </div>
              )}
            </div>

            {(inlineError || (dirty && validationError)) && (
              <p className="deadline-inline-error" role="alert">
                {inlineError ?? validationError}
              </p>
            )}
          </>
        )}
      </div>
    </article>
  );
}

export function CanvasPage({ onRefresh, onOpenCanvasSettings }: CanvasPageProps) {
  const { language, t } = usePreferences();
  const locale = language === "zh" ? "zh-CN" : "en-US";
  const [deadlines, setDeadlines] = useState<CanvasDeadline[]>([]);
  const [filter, setFilter] = useState<TodoFilter>("all");
  const [sortBy, setSortBy] = useState<TodoSort>("due");
  const [autoComplete, setAutoComplete] = useState(false);
  const [composerOpen, setComposerOpen] = useState(false);

  const [newTitle, setNewTitle] = useState("");
  const [newCategory, setNewCategory] = useState("");
  const [newDue, setNewDue] = useState("");
  const [newPlanned, setNewPlanned] = useState("");
  const [newNotes, setNewNotes] = useState("");
  const [creating, setCreating] = useState(false);
  const [createError, setCreateError] = useState<string | null>(null);

  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const loadDeadlines = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [items, autoFlag] = await Promise.all([
        api.listCanvasDeadlines(true),
        api.getCanvasAutoComplete().catch(() => false),
      ]);
      setDeadlines(items);
      setAutoComplete(autoFlag);
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadDeadlines();
  }, [loadDeadlines]);

  useEffect(() => {
    let disposed = false;
    const stops: Array<() => void> = [];
    const register = (eventName: string) => {
      void listen(eventName, () => {
        if (!disposed) void loadDeadlines();
      })
        .then((stop) => {
          if (disposed) stop();
          else stops.push(stop);
        })
        .catch(() => {});
    };
    register("canvas-feed-synced");
    register("schedule-synced");
    register("workspace-data-updated");
    return () => {
      disposed = true;
      for (const stop of stops) stop();
    };
  }, [loadDeadlines]);

  const nowMs = Date.now();

  const { counts, classified } = useMemo(() => {
    const nextCounts = { due: 0, missed: 0, done: 0, removed: 0 };
    const entries = deadlines.map((item) => {
      const bucket = classifyTodo(item, nowMs);
      nextCounts[bucket] += 1;
      return { item, bucket };
    });
    return { counts: nextCounts, classified: entries };
  }, [deadlines, nowMs]);

  const visibleItems = useMemo(() => {
    const filtered = classified.filter(({ bucket }) => {
      if (filter === "removed") return bucket === "removed";
      if (filter === "all") return bucket !== "removed";
      return bucket === filter;
    });

    const rankOf = (item: CanvasDeadline) => {
      const dueMs = parseInstantMs(effectiveDue(item), item.allDay && !item.dueOverrideAt);
      const plannedMs = parseInstantMs(item.plannedAt, false);
      if (sortBy === "planned") {
        // Items with an explicit planned time come first ordered by planned time,
        // followed by items without a planned time ordered by real DDL.
        return {
          tier: plannedMs !== null ? 0 : dueMs !== null ? 1 : 2,
          primary: plannedMs ?? dueMs ?? Number.POSITIVE_INFINITY,
          secondary: dueMs ?? Number.POSITIVE_INFINITY,
        };
      }
      return {
        tier: dueMs !== null ? 0 : plannedMs !== null ? 1 : 2,
        primary: dueMs ?? plannedMs ?? Number.POSITIVE_INFINITY,
        secondary: plannedMs ?? Number.POSITIVE_INFINITY,
      };
    };

    const bucketWeight = (bucket: TodoBucket) => {
      if (filter !== "all") return 0;
      if (bucket === "missed") return 0;
      if (bucket === "due") return 1;
      return 2;
    };

    return [...filtered].sort((left, right) => {
      const bw = bucketWeight(left.bucket) - bucketWeight(right.bucket);
      if (bw !== 0) return bw;
      const lr = rankOf(left.item);
      const rr = rankOf(right.item);
      if (lr.tier !== rr.tier) return lr.tier - rr.tier;
      if (lr.primary !== rr.primary) return lr.primary - rr.primary;
      if (lr.secondary !== rr.secondary) return lr.secondary - rr.secondary;
      return left.item.title.localeCompare(right.item.title);
    });
  }, [classified, filter, sortBy]);

  const toggleSubmission = async (deadline: CanvasDeadline) => {
    try {
      await api.setCanvasSubmission(deadline.id, deadline.submissionStatus !== "submitted");
      await loadDeadlines();
      await onRefresh();
    } catch (cause) {
      setError(errorMessage(cause));
    }
  };

  const handleRemove = async (deadline: CanvasDeadline) => {
    try {
      await api.setTodoRemoved(deadline.id, true);
      setNotice(t("todo.removedNotice"));
      await loadDeadlines();
      await onRefresh();
    } catch (cause) {
      setError(errorMessage(cause));
    }
  };

  const handleRestore = async (deadline: CanvasDeadline) => {
    try {
      await api.setTodoRemoved(deadline.id, false);
      setNotice(t("todo.restoredNotice"));
      await loadDeadlines();
      await onRefresh();
    } catch (cause) {
      setError(errorMessage(cause));
    }
  };

  const handleDeleteForever = async (deadline: CanvasDeadline) => {
    try {
      await api.deleteTodoPermanently(deadline.id);
      await loadDeadlines();
      await onRefresh();
    } catch (cause) {
      setError(errorMessage(cause));
    }
  };

  const handleToggleAutoComplete = async (enabled: boolean) => {
    try {
      const count = await api.setCanvasAutoComplete(enabled);
      setAutoComplete(enabled);
      if (enabled && count > 0) {
        setNotice(t("todo.autoCompleteDone", { count }));
      }
      await loadDeadlines();
      await onRefresh();
    } catch (cause) {
      setError(errorMessage(cause));
    }
  };

  const handleCreateTodo = async (event: FormEvent) => {
    event.preventDefault();
    setCreateError(null);
    const dueIso = toLocalIso(newDue);
    const plannedIso = toLocalIso(newPlanned);
    if (newDue.trim() && !dueIso) {
      setCreateError(t("canvas.invalidRealTime"));
      return;
    }
    if (newPlanned.trim() && !plannedIso) {
      setCreateError(t("canvas.invalidRealTime"));
      return;
    }
    if (plannedIso && !dueIso) {
      setCreateError(t("canvas.planningNeedsDeadline"));
      return;
    }
    if (plannedIso && dueIso && new Date(plannedIso) >= new Date(dueIso)) {
      setCreateError(t("canvas.planningBeforeDeadline"));
      return;
    }
    setCreating(true);
    try {
      await api.createTodoItem({
        title: newTitle.trim(),
        courseName: newCategory.trim() || null,
        dueAt: dueIso,
        plannedAt: plannedIso,
        description: newNotes.trim() || null,
      });
      setNewTitle("");
      setNewCategory("");
      setNewDue("");
      setNewPlanned("");
      setNewNotes("");
      setComposerOpen(false);
      setFilter("all");
      setNotice(t("todo.created"));
      await loadDeadlines();
      await onRefresh();
    } catch (cause) {
      setCreateError(errorMessage(cause));
    } finally {
      setCreating(false);
    }
  };

  const handleCardSaved = async () => {
    await loadDeadlines();
    await onRefresh();
  };

  const toggleSummaryFilter = (target: "due" | "missed" | "done") => {
    setFilter((current) => (current === target ? "all" : target));
  };

  return (
    <section className="page-section todo-page">
      {/* Summary Cards: Due / Missed / Done */}
      <div className="todo-summary" role="group" aria-label="ToDo summary">
        <button
          type="button"
          className={`todo-summary-card todo-summary-card--due${filter === "due" ? " is-active" : ""}`}
          onClick={() => toggleSummaryFilter("due")}
          aria-pressed={filter === "due"}
        >
          <span className="todo-summary-card__label">{t("todo.summaryDue")}</span>
          <strong className="todo-summary-card__count">{counts.due}</strong>
        </button>

        <button
          type="button"
          className={`todo-summary-card todo-summary-card--missed${filter === "missed" ? " is-active" : ""}${counts.missed > 0 ? " has-alert" : ""}`}
          onClick={() => toggleSummaryFilter("missed")}
          aria-pressed={filter === "missed"}
        >
          <span className="todo-summary-card__label">{t("todo.summaryMissed")}</span>
          <strong className="todo-summary-card__count">{counts.missed}</strong>
        </button>

        <button
          type="button"
          className={`todo-summary-card todo-summary-card--done${filter === "done" ? " is-active" : ""}`}
          onClick={() => toggleSummaryFilter("done")}
          aria-pressed={filter === "done"}
        >
          <span className="todo-summary-card__label">{t("todo.summaryDone")}</span>
          <strong className="todo-summary-card__count">{counts.done}</strong>
        </button>
      </div>

      {/* Controls Toolbar: Sort + Removed view + Auto-complete + New ToDo */}
      <div className="todo-toolbar">
        <div className="todo-toolbar__left">
          <div className="ai-pill-tabs ai-pill-tabs--compact" role="radiogroup">
            <button
              type="button"
              role="radio"
              aria-checked={sortBy === "due"}
              className={`ai-pill-tabs__item${sortBy === "due" ? " is-active" : ""}`}
              onClick={() => setSortBy("due")}
            >
              <Icon name="clock" size={13} />
              {t("todo.sortByDue")}
            </button>
            <button
              type="button"
              role="radio"
              aria-checked={sortBy === "planned"}
              className={`ai-pill-tabs__item${sortBy === "planned" ? " is-active" : ""}`}
              onClick={() => setSortBy("planned")}
            >
              <Icon name="sparkles" size={13} />
              {t("todo.sortByPlanned")}
            </button>
          </div>

          {filter !== "all" && filter !== "removed" && (
            <button
              type="button"
              className="ai-filter-chip"
              onClick={() => setFilter("all")}
            >
              {t("todo.filterAll")}
            </button>
          )}

          <button
            type="button"
            className={`ai-filter-chip${filter === "removed" ? " is-active" : ""}`}
            onClick={() => setFilter((current) => (current === "removed" ? "all" : "removed"))}
            aria-pressed={filter === "removed"}
          >
            <Icon name="trash" size={12} />
            {t("todo.summaryRemoved")} ({counts.removed})
          </button>
        </div>

        <div className="todo-toolbar__right">
          <div
            className="toggle-label switch-inline-row"
            onClick={() => void handleToggleAutoComplete(!autoComplete)}
          >
            <span>{t("todo.autoCompleteCanvas")}</span>
            <M3Switch
              checked={autoComplete}
              label={t("todo.autoCompleteCanvas")}
              onChange={(checked) => void handleToggleAutoComplete(checked)}
            />
          </div>

          <button
            type="button"
            className="btn btn--filled btn--compact"
            onClick={() => {
              setComposerOpen((open) => !open);
              setCreateError(null);
            }}
          >
            <Icon name={composerOpen ? "close" : "plus"} size={15} />
            {composerOpen ? t("common.cancel") : t("todo.addNew")}
          </button>
        </div>
      </div>

      {/* Inline Personal ToDo Composer */}
      {composerOpen && (
        <form className="todo-composer" onSubmit={(event) => void handleCreateTodo(event)}>
          <div className="todo-composer__head">
            <h3>{t("todo.createTitle")}</h3>
          </div>
          <div className="todo-composer__grid">
            <label className="field">
              <span>{t("todo.titleLabel")}</span>
              <input
                value={newTitle}
                onChange={(event) => setNewTitle(event.target.value)}
                placeholder={t("todo.titlePlaceholder")}
                maxLength={200}
                required
                autoFocus
              />
            </label>
            <label className="field">
              <span>{t("todo.categoryLabel")}</span>
              <input
                value={newCategory}
                onChange={(event) => setNewCategory(event.target.value)}
                placeholder={t("todo.categoryPlaceholder")}
                maxLength={120}
              />
            </label>
            <label className="field">
              <span>{t("canvas.realDue")}</span>
              <M3DateTimePicker
                mode="datetime-local"
                value={newDue}
                aria-label={t("canvas.realDue")}
                onChange={(next) => {
                  setNewDue(next);
                  setCreateError(null);
                }}
              />
            </label>
            <label className="field">
              <span>{t("canvas.plannedTime")}</span>
              <M3DateTimePicker
                mode="datetime-local"
                value={newPlanned}
                aria-label={t("canvas.plannedTime")}
                onChange={(next) => {
                  setNewPlanned(next);
                  setCreateError(null);
                }}
              />
            </label>
          </div>
          <label className="field">
            <span>{t("todo.notesLabel")}</span>
            <input
              value={newNotes}
              onChange={(event) => setNewNotes(event.target.value)}
              placeholder={t("todo.notesPlaceholder")}
              maxLength={2000}
            />
          </label>
          {createError && (
            <p className="deadline-inline-error" role="alert">
              {createError}
            </p>
          )}
          <div className="todo-composer__actions">
            <button
              type="button"
              className="btn btn--text btn--compact"
              onClick={() => setComposerOpen(false)}
              disabled={creating}
            >
              {t("common.cancel")}
            </button>
            <button
              type="submit"
              className="btn btn--filled btn--compact"
              disabled={creating || !newTitle.trim()}
            >
              <Icon name="plus" size={14} />
              {t("todo.createSubmit")}
            </button>
          </div>
        </form>
      )}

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
          icon="list-check"
          title={t("todo.emptyTitle")}
          description={t("todo.emptyHint")}
          actionLabel={onOpenCanvasSettings ? t("canvas.openSettings") : undefined}
          onAction={onOpenCanvasSettings}
        />
      ) : visibleItems.length === 0 ? (
        <div className="ai-pane-empty">
          <Icon name={filter === "removed" ? "trash" : "list-check"} size={24} />
          <p>{filter === "removed" ? t("todo.emptyRemoved") : t("todo.emptyGroup")}</p>
        </div>
      ) : (
        <div className="deadline-list">
          {visibleItems.map(({ item, bucket }) => (
            <TodoCard
              key={item.id}
              deadline={item}
              bucket={bucket}
              locale={locale}
              onToggleSubmission={toggleSubmission}
              onRemove={handleRemove}
              onRestore={handleRestore}
              onDeleteForever={handleDeleteForever}
              onSaved={handleCardSaved}
            />
          ))}
        </div>
      )}
    </section>
  );
}
