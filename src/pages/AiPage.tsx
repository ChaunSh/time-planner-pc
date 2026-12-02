import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { formatMonthDayWeekday, formatTime } from "../calendar/date";
import { Icon } from "../components/Icon";
import { M3Select } from "../components/M3Select";
import { useAppInfo } from "../hooks/useAppInfo";
import { usePreferences } from "../i18n";
import { errorMessage } from "../services/tauri";
import { winApi } from "../services/windowsApi";
import type { ActivitySuggestion, AiClassification, AiConfig, AiRun, CachedMailSummary } from "../types";

type SourceTab = "mail" | "text";
type ReviewTab = "pending" | "reviewed" | "runs";
type MailFilter = "all" | "unanalyzed" | "high";
type Edit = {
  id: string;
  title: string;
  description: string;
  location: string;
  startAt: string;
  endAt: string;
  eventType: string;
};

const VALID_EVENT_TYPES = ["activity", "exam", "deadline", "personal", "course"] as const;

function normalizeEventType(raw: unknown): string {
  return typeof raw === "string" && (VALID_EVENT_TYPES as readonly string[]).includes(raw)
    ? raw
    : "activity";
}

function formatRange(startAt: string, endAt: string, locale: string): string {
  const start = new Date(startAt);
  const end = new Date(endAt);
  if (Number.isNaN(start.getTime()) || Number.isNaN(end.getTime())) {
    return `${startAt} – ${endAt}`;
  }
  return `${formatMonthDayWeekday(start, locale)} · ${formatTime(start, locale)}–${formatTime(end, locale)}`;
}

function localized(s: ActivitySuggestion, lang: "zh" | "en") {
  try {
    const v = JSON.parse(s.bilingualJson ?? "null");
    return {
      title: v?.title?.[lang] || s.title,
      description: v?.description?.[lang] || s.description || "",
      location: v?.location?.[lang] || s.location || "",
      importance: v?.importance as string | undefined,
      eventType: normalizeEventType(v?.eventType),
    };
  } catch {
    return {
      title: s.title,
      description: s.description ?? "",
      location: s.location ?? "",
      importance: undefined,
      eventType: "activity",
    };
  }
}

function importanceClass(importance: string | undefined): string {
  if (importance === "high") return "status-badge status-badge--error";
  if (importance === "medium") return "status-badge status-badge--tertiary";
  return "status-badge";
}

function isPersonalMicrosoftAccount(account: string | null): boolean {
  if (!account) return false;
  const lower = account.trim().toLowerCase();
  return (
    lower.endsWith("@outlook.com") ||
    lower.endsWith("@hotmail.com") ||
    lower.endsWith("@live.com") ||
    lower.endsWith("@msn.com") ||
    lower.includes("@outlook.") ||
    lower.includes("@hotmail.") ||
    lower.includes("@live.")
  );
}

function extractEmailAddress(raw: string): string {
  const angle = raw.match(/<([^<>\s]+@[^<>\s]+)>/);
  if (angle?.[1]) return angle[1].trim();
  const bare = raw.match(/[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/);
  return bare?.[0]?.trim() ?? "";
}

function buildOutlookInboxUrl(account: string | null): string {
  return isPersonalMicrosoftAccount(account)
    ? "https://outlook.live.com/mail/0/"
    : "https://outlook.office.com/mail/";
}

function buildOutlookEmailUrl(email: CachedMailSummary, account: string | null): string {
  const base = isPersonalMicrosoftAccount(account)
    ? "https://outlook.live.com/mail/0/deeplink/search"
    : "https://outlook.office.com/mail/deeplink/search";
  const subject = (email.subject ?? "").replace(/["\r\n]+/g, " ").trim().slice(0, 120);
  const sender = extractEmailAddress(email.from ?? "");
  const parts: string[] = [];
  if (subject) parts.push(`subject:"${subject}"`);
  if (sender) parts.push(`from:${sender}`);
  if (parts.length === 0) return buildOutlookInboxUrl(account);
  return `${base}?query=${encodeURIComponent(parts.join(" "))}`;
}

export function AiPage({
  onRefresh,
  onOpenSettings,
}: {
  onRefresh: () => Promise<void> | void;
  onOpenSettings?: () => void;
}) {
  void onOpenSettings;
  const { info } = useAppInfo();
  const { language, t } = usePreferences();
  const locale = language === "zh" ? "zh-CN" : "en-US";

  const [config, setConfig] = useState<AiConfig | null>(null);
  const [classifications, setClassifications] = useState<AiClassification[]>([]);
  const [suggestions, setSuggestions] = useState<ActivitySuggestion[]>([]);
  const [runs, setRuns] = useState<AiRun[]>([]);
  const [cachedMail, setCachedMail] = useState<CachedMailSummary[]>([]);
  const [mailAccount, setMailAccount] = useState<string | null>(null);
  const [analyzedUids, setAnalyzedUids] = useState<string[]>([]);

  const [sourceTab, setSourceTab] = useState<SourceTab>("mail");
  const [reviewTab, setReviewTab] = useState<ReviewTab>("pending");
  const [mailFilter, setMailFilter] = useState<MailFilter>("all");
  const [searchQuery, setSearchQuery] = useState("");
  const [text, setText] = useState("");

  const [busy, setBusy] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [analyzingUid, setAnalyzingUid] = useState<string | null>(null);
  const [batchProgress, setBatchProgress] = useState<{ current: number; total: number } | null>(null);
  const batchCancelRef = useRef(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [edit, setEdit] = useState<Edit | null>(null);
  const [categoryOverrides, setCategoryOverrides] = useState<Record<string, string>>({});

  const loadWorkspace = useCallback(async (showSpinner = false) => {
    if (showSpinner) setRefreshing(true);
    try {
      const [nextConfig, nextSuggestions, nextRuns, nextClassifications, nextAnalyzed] = await Promise.all([
        winApi.getAiConfig(),
        winApi.listActivitySuggestions(),
        winApi.listAiRuns(15),
        winApi.listAiClassifications(),
        winApi.listAnalyzedEmailUids().catch(() => [] as string[]),
      ]);
      setConfig(nextConfig);
      setSuggestions(nextSuggestions);
      setRuns(nextRuns);
      setClassifications(nextClassifications);
      setAnalyzedUids(nextAnalyzed);
      try {
        const [mailValue, authValue] = await Promise.all([
          winApi.listCachedMail(),
          winApi.mailServiceCall<{ account?: string | null }>("auth_status").catch(() => null),
        ]);
        setCachedMail(mailValue.emails);
        setMailAccount(authValue?.account ?? null);
      } catch {
        setCachedMail([]);
      }
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      if (showSpinner) setRefreshing(false);
    }
  }, []);

  useEffect(() => {
    if (info?.platform !== "windows") return;
    void loadWorkspace(false);
  }, [info?.platform, loadWorkspace]);

  useEffect(() => {
    if (info?.platform !== "windows") return;
    let active = true;
    let unlisten: (() => void) | undefined;
    void listen("ai-classification-updated", () => {
      void winApi
        .listAiClassifications()
        .then((value) => {
          if (active) setClassifications(value);
        })
        .catch(() => {});
      void winApi
        .listAiRuns(15)
        .then((value) => {
          if (active) setRuns(value);
        })
        .catch(() => {});
    })
      .then((stop) => {
        if (active) unlisten = stop;
        else stop();
      })
      .catch(() => {});
    return () => {
      active = false;
      unlisten?.();
    };
  }, [info?.platform]);

  const localizedById = useMemo(() => {
    const map = new Map<string, ReturnType<typeof localized>>();
    for (const suggestion of suggestions) {
      map.set(suggestion.id, localized(suggestion, language));
    }
    return map;
  }, [suggestions, language]);

  const analyzedUidSet = useMemo(() => new Set(analyzedUids), [analyzedUids]);

  const classificationByUid = useMemo(() => {
    const map = new Map<string, AiClassification>();
    for (const item of classifications) {
      if (item.sourceKind === "email" && item.sourceRef && !map.has(item.sourceRef)) {
        map.set(item.sourceRef, item);
      }
    }
    return map;
  }, [classifications]);

  const { pending, reviewed } = useMemo(() => {
    const pendingItems: ActivitySuggestion[] = [];
    const reviewedItems: ActivitySuggestion[] = [];
    for (const item of suggestions) {
      if (item.status === "pending") pendingItems.push(item);
      else reviewedItems.push(item);
    }
    return { pending: pendingItems, reviewed: reviewedItems };
  }, [suggestions]);

  const unanalyzedEmails = useMemo(
    () => cachedMail.filter((email) => email.hasBody && !analyzedUidSet.has(email.uid)),
    [cachedMail, analyzedUidSet],
  );

  const filteredMail = useMemo(() => {
    const query = searchQuery.trim().toLowerCase();
    return cachedMail.filter((email) => {
      if (mailFilter === "unanalyzed" && analyzedUidSet.has(email.uid)) return false;
      if (mailFilter === "high" && classificationByUid.get(email.uid)?.importance !== "high") return false;
      if (!query) return true;
      return (
        (email.subject || "").toLowerCase().includes(query) ||
        (email.from || "").toLowerCase().includes(query)
      );
    });
  }, [cachedMail, mailFilter, searchQuery, analyzedUidSet, classificationByUid]);

  if (info?.platform !== "windows") {
    return (
      <section className="page-section">
        <div className="empty-state">
          <Icon name="sparkles" size={28} />
          <h2>{t("ai.windowsOnly")}</h2>
        </div>
      </section>
    );
  }

  const refreshAnalysisLists = async () => {
    const [nextSuggestions, nextRuns, nextClassifications, nextAnalyzed] = await Promise.all([
      winApi.listActivitySuggestions(),
      winApi.listAiRuns(15),
      winApi.listAiClassifications(),
      winApi.listAnalyzedEmailUids().catch(() => [] as string[]),
    ]);
    setSuggestions(nextSuggestions);
    setRuns(nextRuns);
    setClassifications(nextClassifications);
    setAnalyzedUids(nextAnalyzed);
  };

  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await action();
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  };

  const analyzeText = () =>
    run(async () => {
      const result = await winApi.analyzeText({ text });
      await refreshAnalysisLists();
      setNotice(
        result.cached
          ? t("ai.cacheHitCount", { count: result.suggestions.length })
          : t("ai.analyzed", { count: result.suggestions.length }),
      );
      if (result.suggestions.length > 0) {
        setReviewTab("pending");
      } else {
        setText("");
      }
    });

  const analyzeEmail = (email: CachedMailSummary) =>
    run(async () => {
      setAnalyzingUid(email.uid);
      try {
        const result = await winApi.analyzeCachedEmail(email.uid);
        await refreshAnalysisLists();
        setNotice(
          result.cached
            ? t("ai.cacheHitCount", { count: result.suggestions.length })
            : t("ai.analyzed", { count: result.suggestions.length }),
        );
        if (result.suggestions.length > 0) {
          setReviewTab("pending");
        }
      } finally {
        setAnalyzingUid(null);
      }
    });

  const analyzeAllUnanalyzed = async () => {
    const targets = [...unanalyzedEmails];
    if (targets.length === 0 || busy) return;
    batchCancelRef.current = false;
    setBusy(true);
    setError(null);
    setNotice(null);
    let analyzedCount = 0;
    let cachedCount = 0;
    let suggestionCount = 0;
    let failedCount = 0;
    let lastError: string | null = null;
    try {
      for (let index = 0; index < targets.length; index += 1) {
        if (batchCancelRef.current) break;
        const email = targets[index];
        setBatchProgress({ current: index + 1, total: targets.length });
        setAnalyzingUid(email.uid);
        try {
          const result = await winApi.analyzeCachedEmail(email.uid);
          if (result.cached) cachedCount += 1;
          else analyzedCount += 1;
          suggestionCount += result.suggestions.length;
          await refreshAnalysisLists();
        } catch (cause) {
          failedCount += 1;
          lastError = errorMessage(cause);
        }
      }
      if (suggestionCount > 0) {
        setReviewTab("pending");
      }
      if (failedCount > 0) {
        setNotice(
          t("ai.batchDoneWithErrors", {
            analyzed: analyzedCount,
            cached: cachedCount,
            suggestions: suggestionCount,
            failed: failedCount,
          }),
        );
        if (lastError) setError(lastError);
      } else {
        setNotice(
          t("ai.batchDone", {
            analyzed: analyzedCount,
            cached: cachedCount,
            suggestions: suggestionCount,
          }),
        );
      }
    } finally {
      setAnalyzingUid(null);
      setBatchProgress(null);
      batchCancelRef.current = false;
      setBusy(false);
    }
  };

  const openOutlookUrl = async (url: string) => {
    try {
      await winApi.openExternalUrl(url);
    } catch (cause) {
      setError(errorMessage(cause));
    }
  };

  const accept = (suggestion: ActivitySuggestion) =>
    run(async () => {
      const copy = localizedById.get(suggestion.id) ?? localized(suggestion, language);
      const selectedType =
        edit?.id === suggestion.id
          ? edit.eventType
          : categoryOverrides[suggestion.id] ?? copy.eventType;
      const values =
        edit?.id === suggestion.id ? edit : { ...copy, startAt: suggestion.startAt, endAt: suggestion.endAt };
      await winApi.acceptActivitySuggestionEdit(suggestion.id, {
        title: values.title,
        description: values.description,
        location: values.location,
        startAt: values.startAt,
        endAt: values.endAt,
        allDay: false,
        eventType: selectedType,
      });
      setSuggestions(await winApi.listActivitySuggestions());
      setEdit(null);
      setNotice(t("ai.accepted", { title: values.title }));
      await onRefresh();
    });

  const reject = (suggestion: ActivitySuggestion) =>
    run(async () => {
      await winApi.rejectActivitySuggestion(suggestion.id);
      setSuggestions(await winApi.listActivitySuggestions());
      setNotice(t("ai.rejected"));
    });

  return (
    <section className="page-section ai-page">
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
            type="button"
            className="icon-button icon-button--small"
            onClick={() => setError(null)}
            aria-label={t("common.close")}
          >
            <Icon name="close" size={15} />
          </button>
        </div>
      )}

      <div className="ai-workspace">
        {/* Left Pane: Cached Mail & Manual Text */}
        <section className="ai-panel">
          <div className="ai-panel__head">
            <div className="ai-pill-tabs" role="tablist">
              <button
                type="button"
                role="tab"
                aria-selected={sourceTab === "mail"}
                className={`ai-pill-tabs__item${sourceTab === "mail" ? " is-active" : ""}`}
                onClick={() => setSourceTab("mail")}
              >
                <Icon name="mail" size={15} />
                {t("ai.tabMail")}
                <span className="ai-pill-tabs__count">{cachedMail.length}</span>
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={sourceTab === "text"}
                className={`ai-pill-tabs__item${sourceTab === "text" ? " is-active" : ""}`}
                onClick={() => setSourceTab("text")}
              >
                <Icon name="sparkles" size={15} />
                {t("ai.tabText")}
              </button>
            </div>

            <div className="ai-topbar__actions">
              <button
                className="btn btn--tonal btn--compact"
                type="button"
                disabled={busy || refreshing}
                onClick={() => void loadWorkspace(true)}
              >
                <Icon name="refresh" size={14} />
                {t("ai.refreshMail")}
              </button>
              {sourceTab === "mail" && (
                <button
                  type="button"
                  className="btn btn--filled btn--compact"
                  disabled={busy || unanalyzedEmails.length === 0 || !config?.hasApiKey}
                  onClick={() => void analyzeAllUnanalyzed()}
                >
                  <Icon name="sparkles" size={14} />
                  {t("ai.analyzeAll", { count: unanalyzedEmails.length })}
                </button>
              )}
            </div>
          </div>

          {batchProgress && (
            <div className="ai-batch-bar" role="status">
              <div className="ai-batch-bar__copy">
                <span className="spinner ai-batch-bar__spinner" />
                <span>
                  {t("ai.batchProgress", {
                    current: batchProgress.current,
                    total: batchProgress.total,
                  })}
                </span>
              </div>
              <div className="ai-batch-bar__track" aria-hidden="true">
                <div
                  className="ai-batch-bar__fill"
                  style={{ width: `${Math.round((batchProgress.current / batchProgress.total) * 100)}%` }}
                />
              </div>
              <button
                type="button"
                className="btn btn--text btn--compact"
                onClick={() => {
                  batchCancelRef.current = true;
                }}
              >
                {t("ai.batchStop")}
              </button>
            </div>
          )}

          {sourceTab === "mail" ? (
            <div className="ai-mail-pane">
              <div className="ai-mail-controls">
                <div className="ai-filter-chips" role="group">
                  {(
                    [
                      ["all", t("ai.filterAll")],
                      ["unanalyzed", t("ai.filterUnanalyzed")],
                      ["high", t("ai.filterHigh")],
                    ] as const
                  ).map(([id, label]) => (
                    <button
                      key={id}
                      type="button"
                      className={`ai-filter-chip${mailFilter === id ? " is-active" : ""}`}
                      onClick={() => setMailFilter(id)}
                    >
                      {label}
                    </button>
                  ))}
                </div>
                <input
                  className="ai-search-input"
                  type="search"
                  value={searchQuery}
                  onChange={(event) => setSearchQuery(event.target.value)}
                  placeholder={t("ai.searchMail")}
                />
              </div>

              {filteredMail.length === 0 ? (
                <div className="ai-pane-empty">
                  <Icon name="mail" size={24} />
                  <p>{t("ai.noCachedMail")}</p>
                </div>
              ) : (
                <div className="ai-mail-list">
                  {filteredMail.map((email) => {
                    const classification = classificationByUid.get(email.uid);
                    const isAnalyzed = analyzedUidSet.has(email.uid);
                    const isRowBusy = analyzingUid === email.uid;
                    return (
                      <article
                        key={email.uid}
                        className={`ai-mail-card${isAnalyzed ? " is-analyzed" : ""}`}
                      >
                        <div className="ai-mail-card__body">
                          <div className="ai-mail-card__badges">
                            {classification && (
                              <span className={importanceClass(classification.importance)}>
                                {t(
                                  classification.importance === "high"
                                    ? "ai.high"
                                    : classification.importance === "low"
                                      ? "ai.low"
                                      : "ai.medium",
                                )}
                              </span>
                            )}
                            {isAnalyzed && (
                              <span className="status-badge status-badge--primary">
                                {t("ai.analyzedBadge")}
                              </span>
                            )}
                            {email.receivedAt && (
                              <small className="ai-mail-card__time">
                                {new Date(email.receivedAt).toLocaleString(locale)}
                              </small>
                            )}
                          </div>
                          <strong>{email.subject || t("settings.mailNoSubject")}</strong>
                          <p className="ai-mail-card__from">{email.from}</p>
                          {classification && (
                            <p className="ai-mail-card__reason">
                              {language === "zh" ? classification.reasonZh : classification.reasonEn}
                            </p>
                          )}
                        </div>
                        <div className="ai-mail-card__actions">
                          <button
                            className="btn btn--text btn--compact"
                            type="button"
                            title={t("ai.openOutlook")}
                            onClick={() => void openOutlookUrl(buildOutlookEmailUrl(email, mailAccount))}
                          >
                            <Icon name="external-link" size={14} />
                            {t("ai.openOutlook")}
                          </button>
                          <button
                            className={`btn ${isAnalyzed ? "btn--text" : "btn--tonal"} btn--compact ai-mail-card__action`}
                            type="button"
                            onClick={() => void analyzeEmail(email)}
                            disabled={busy || !email.hasBody}
                          >
                            <Icon name="sparkles" size={14} />
                            {isRowBusy
                              ? t("ai.analyzing")
                              : !email.hasBody
                                ? email.fetchStatus === "message_size_limit"
                                  ? t("ai.mailTooLarge")
                                  : t("ai.noBody")
                                : t("ai.analyzeEmail")}
                          </button>
                        </div>
                      </article>
                    );
                  })}
                </div>
              )}
            </div>
          ) : (
            <div className="ai-text-pane">
              <p className="ai-text-pane__hint">{t("ai.analyzeBody")}</p>
              <textarea
                className="ai-text-pane__input"
                value={text}
                onChange={(event) => setText(event.target.value)}
                rows={10}
                placeholder={t("ai.textPlaceholder")}
                maxLength={20000}
              />
              <div className="ai-text-pane__footer">
                <span className="rail-muted">{text.length} / 20000</span>
                <button
                  className="btn btn--filled"
                  type="button"
                  onClick={() => void analyzeText()}
                  disabled={busy || !text.trim()}
                >
                  <Icon name="sparkles" size={16} />
                  {busy ? t("ai.analyzing") : t("ai.analyze")}
                </button>
              </div>
            </div>
          )}
        </section>

        {/* Right Pane: Review Queue, Reviewed, Audit Runs */}
        <aside className="ai-panel ai-panel--review">
          <div className="ai-panel__head">
            <h3 className="ai-panel__title">{t("ai.reviewQueue")}</h3>
            <div className="ai-pill-tabs ai-pill-tabs--compact" role="tablist">
              <button
                type="button"
                role="tab"
                aria-selected={reviewTab === "pending"}
                className={`ai-pill-tabs__item${reviewTab === "pending" ? " is-active" : ""}`}
                onClick={() => setReviewTab("pending")}
              >
                {t("ai.tabPending")}
                <span className="ai-pill-tabs__count">{pending.length}</span>
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={reviewTab === "reviewed"}
                className={`ai-pill-tabs__item${reviewTab === "reviewed" ? " is-active" : ""}`}
                onClick={() => setReviewTab("reviewed")}
              >
                {t("ai.tabReviewed")}
                <span className="ai-pill-tabs__count">{reviewed.length}</span>
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={reviewTab === "runs"}
                className={`ai-pill-tabs__item${reviewTab === "runs" ? " is-active" : ""}`}
                onClick={() => setReviewTab("runs")}
              >
                {t("ai.tabRuns")}
              </button>
            </div>
          </div>

          {reviewTab === "pending" && (
            <div className="ai-review-list">
              {pending.length === 0 ? (
                <div className="ai-pane-empty">
                  <Icon name="check" size={24} />
                  <p>{t("ai.noPending")}</p>
                </div>
              ) : (
                pending.map((suggestion) => {
                  const visible = localizedById.get(suggestion.id) ?? localized(suggestion, language);
                  const current = edit?.id === suggestion.id ? edit : null;
                  const selectedCategory =
                    current?.eventType ?? categoryOverrides[suggestion.id] ?? visible.eventType;
                  const categoryOptions = [
                    { value: "activity", label: t("calendar.typeActivity") },
                    { value: "exam", label: t("calendar.typeExam") },
                    { value: "deadline", label: t("calendar.typeDeadline") },
                    { value: "personal", label: t("calendar.typePersonal") },
                    { value: "course", label: t("calendar.typeCourse") },
                  ];
                  return (
                    <article key={suggestion.id} className="ai-suggestion-card">
                      <div className="ai-suggestion-head">
                        <strong>{visible.title}</strong>
                        <div className="ai-suggestion-badges">
                          {visible.importance && (
                            <span className={importanceClass(visible.importance)}>
                              {t(
                                visible.importance === "high"
                                  ? "ai.high"
                                  : visible.importance === "low"
                                    ? "ai.low"
                                    : "ai.medium",
                              )}
                            </span>
                          )}
                          <span className="status-badge">{Math.round(suggestion.confidence * 100)}%</span>
                        </div>
                      </div>
                      <p className="ai-suggestion-time">
                        <Icon name="clock" size={12} />
                        {formatRange(suggestion.startAt, suggestion.endAt, locale)}
                      </p>
                      {visible.location && (
                        <p className="ai-suggestion-loc">
                          <Icon name="pin" size={12} />
                          {visible.location}
                        </p>
                      )}
                      {visible.description && <p className="ai-suggestion-body">{visible.description}</p>}

                      <div className="ai-suggestion-category">
                        <span>{t("ai.eventCategory")}</span>
                        <M3Select
                          value={selectedCategory}
                          aria-label={t("ai.eventCategory")}
                          onChange={(next) => {
                            setCategoryOverrides((prev) => ({ ...prev, [suggestion.id]: next }));
                            if (current) {
                              setEdit({ ...current, eventType: next });
                            }
                          }}
                          options={categoryOptions}
                        />
                      </div>

                      {current && (
                        <div className="ai-suggestion-editor">
                          {(["title", "location", "description", "startAt", "endAt"] as const).map((field) => (
                            <label className="field" key={field}>
                              <span>
                                {t(
                                  field === "title"
                                    ? "ai.editTitle"
                                    : field === "location"
                                      ? "ai.editLocation"
                                      : field === "description"
                                        ? "ai.editDescription"
                                        : field === "startAt"
                                          ? "ai.editStart"
                                          : "ai.editEnd",
                                )}
                              </span>
                              <input
                                value={current[field]}
                                onChange={(event) => setEdit({ ...current, [field]: event.target.value })}
                              />
                            </label>
                          ))}
                          <p className="rail-muted">{t("ai.editTimeHelp")}</p>
                        </div>
                      )}

                      <div className="ai-suggestion-actions">
                        <button
                          className="btn btn--filled btn--compact"
                          type="button"
                          onClick={() => void accept(suggestion)}
                          disabled={busy}
                        >
                          <Icon name="check" size={14} />
                          {t("ai.accept")}
                        </button>
                        <button
                          className="btn btn--tonal btn--compact"
                          type="button"
                          disabled={busy}
                          onClick={() =>
                            setEdit(
                              current
                                ? null
                                : {
                                    id: suggestion.id,
                                    title: visible.title,
                                    description: visible.description,
                                    location: visible.location,
                                    startAt: suggestion.startAt,
                                    endAt: suggestion.endAt,
                                    eventType: selectedCategory,
                                  },
                            )
                          }
                        >
                          {current ? t("common.cancel") : t("ai.edit")}
                        </button>
                        <button
                          className="btn btn--text btn--compact"
                          type="button"
                          onClick={() => void reject(suggestion)}
                          disabled={busy}
                        >
                          {t("ai.reject")}
                        </button>
                      </div>
                    </article>
                  );
                })
              )}
            </div>
          )}

          {reviewTab === "reviewed" && (
            <div className="ai-reviewed-list">
              {reviewed.length === 0 ? (
                <div className="ai-pane-empty">
                  <p>{t("ai.noPending")}</p>
                </div>
              ) : (
                reviewed.map((suggestion) => (
                  <div key={suggestion.id} className="ai-reviewed-row">
                    <Icon name={suggestion.status === "accepted" ? "check" : "close"} size={15} />
                    <div>
                      <strong>{(localizedById.get(suggestion.id) ?? localized(suggestion, language)).title}</strong>
                      <p>{formatRange(suggestion.startAt, suggestion.endAt, locale)}</p>
                    </div>
                    <span
                      className={`status-badge${suggestion.status === "accepted" ? " status-badge--primary" : ""}`}
                    >
                      {suggestion.status === "accepted" ? t("ai.statusAccepted") : t("ai.statusRejected")}
                    </span>
                  </div>
                ))
              )}
            </div>
          )}

          {reviewTab === "runs" && (
            <div className="ai-runs-pane">
              <p className="rail-muted">{t("ai.auditBody")}</p>
              {runs.length === 0 ? (
                <div className="ai-pane-empty">
                  <p>{t("ai.noRuns")}</p>
                </div>
              ) : (
                <div className="ai-run-list">
                  {runs.map((item) => (
                    <div key={item.id} className="ai-run-row">
                      <span
                        className={`status-badge${item.status === "success" ? " status-badge--primary" : " status-badge--error"}`}
                      >
                        {item.status}
                      </span>
                      <span>{item.model}</span>
                      <code>{item.promptSha256.slice(0, 10)}</code>
                      <small>{new Date(item.createdAt).toLocaleString(locale)}</small>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}
        </aside>
      </div>
    </section>
  );
}
