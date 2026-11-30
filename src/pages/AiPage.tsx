import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Icon } from "../components/Icon";
import { useAppInfo } from "../hooks/useAppInfo";
import { usePreferences } from "../i18n";
import { errorMessage } from "../services/tauri";
import { winApi } from "../services/windowsApi";
import type { ActivitySuggestion, AiClassification, AiConfig, AiRun, CachedMailSummary } from "../types";

function formatRange(startAt: string, endAt: string, locale: string): string {
  const start = new Date(startAt);
  const end = new Date(endAt);
  if (Number.isNaN(start.getTime()) || Number.isNaN(end.getTime())) {
    return `${startAt} – ${endAt}`;
  }
  const date = new Intl.DateTimeFormat(locale, {
    month: "short",
    day: "numeric",
    weekday: "short",
  }).format(start);
  const time = new Intl.DateTimeFormat(locale, {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
  return `${date} · ${time.format(start)}–${time.format(end)}`;
}

function localized(s: ActivitySuggestion, lang: "zh" | "en") {
  try {
    const v = JSON.parse(s.bilingualJson ?? "null");
    return { title: v?.title?.[lang] || s.title, description: v?.description?.[lang] || s.description || "", location: v?.location?.[lang] || s.location || "", importance: v?.importance as string | undefined };
  } catch { return { title: s.title, description: s.description ?? "", location: s.location ?? "", importance: undefined }; }
}
type Edit = { id: string; title: string; description: string; location: string; startAt: string; endAt: string };

export function AiPage({ onRefresh }: { onRefresh: () => Promise<void> | void }) {
  const { info } = useAppInfo();
  const { language, t } = usePreferences();
  const locale = language === "zh" ? "zh-CN" : "en-US";
  const [config, setConfig] = useState<AiConfig | null>(null);
  const [showConfig, setShowConfig] = useState(false);
  const [baseUrl, setBaseUrl] = useState("");
  const [model, setModel] = useState("");
  const [apiKey, setApiKey] = useState("");
  const [rules, setRules] = useState("");
  const [temperature, setTemperature] = useState(0.1);
  const [timeoutSeconds, setTimeoutSeconds] = useState(60);
  const [maxRetries, setMaxRetries] = useState(0);
  const [classifications, setClassifications] = useState<AiClassification[]>([]);
  const [text, setText] = useState("");
  const [suggestions, setSuggestions] = useState<ActivitySuggestion[]>([]);
  const [runs, setRuns] = useState<AiRun[]>([]);
  const [cachedMail, setCachedMail] = useState<CachedMailSummary[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [edit, setEdit] = useState<Edit | null>(null);

  const load = async () => {
    try {
      const [nextConfig, nextSuggestions, nextRuns, nextClassifications] = await Promise.all([
        winApi.getAiConfig(),
        winApi.listActivitySuggestions(),
        winApi.listAiRuns(10),
        winApi.listAiClassifications(),
      ]);
      setConfig(nextConfig);
      setBaseUrl(nextConfig.baseUrl);
      setModel(nextConfig.model);
      setRules(nextConfig.classificationRules);
      setTemperature(nextConfig.temperature);
      setTimeoutSeconds(nextConfig.timeoutSeconds);
      setMaxRetries(nextConfig.maxRetries);
      setClassifications(nextClassifications);
      setSuggestions(nextSuggestions);
      setRuns(nextRuns);
      void winApi
        .listCachedMail()
        .then((value) => setCachedMail(value.emails))
        .catch(() => setCachedMail([]));
    } catch (cause) {
      setError(errorMessage(cause));
    }
  };

  useEffect(() => {
    if (info?.platform !== "windows") return;
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [info?.platform]);

  useEffect(() => {
    if (info?.platform !== "windows") return;
    let active = true;
    let unlisten: (() => void) | undefined;
    void listen("ai-classification-updated", () => {
      void winApi.listAiClassifications().then((value) => { if (active) setClassifications(value); }).catch(() => {});
      void winApi.listAiRuns(10).then((value) => { if (active) setRuns(value); }).catch(() => {});
    }).then((stop) => {
      if (active) unlisten = stop;
      else stop();
    }).catch(() => {});
    return () => { active = false; unlisten?.(); };
  }, [info?.platform]);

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

  const saveConfig = () =>
    run(async () => {
      const saved = await winApi.setAiConfig({
        baseUrl,
        model,
        apiKey: apiKey.trim() ? apiKey.trim() : null,
        classificationRules: rules, temperature, timeoutSeconds, maxRetries,
        autoClassifyEmail: config?.autoClassifyEmail ?? false,
      });
      setConfig(saved);
      setApiKey("");
      setShowConfig(false);
      setNotice(t("ai.configSaved"));
    });

  const analyze = () =>
    run(async () => {
      const result = await winApi.analyzeText({ text });
      setSuggestions(await winApi.listActivitySuggestions());
      setRuns(await winApi.listAiRuns(10));
      setClassifications(await winApi.listAiClassifications());
      setNotice(t("ai.analyzed", { count: result.suggestions.length }));
      if (result.suggestions.length === 0) {
        setText("");
      }
    });

  const analyzeEmail = (email: CachedMailSummary) =>
    run(async () => {
      const result = await winApi.analyzeCachedEmail(email.uid);
      setSuggestions(await winApi.listActivitySuggestions());
      setRuns(await winApi.listAiRuns(10));
      setClassifications(await winApi.listAiClassifications());
      setNotice(t("ai.analyzed", { count: result.suggestions.length }));
    });

  const accept = (suggestion: ActivitySuggestion) =>
    run(async () => {
      const text = localized(suggestion, language);
      const values = edit?.id === suggestion.id ? edit : { ...text, startAt: suggestion.startAt, endAt: suggestion.endAt };
      await winApi.acceptActivitySuggestionEdit(suggestion.id, { title: values.title, description: values.description, location: values.location, startAt: values.startAt, endAt: values.endAt, allDay: false, eventType: "personal" });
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

  const pending = suggestions.filter((item) => item.status === "pending");
  const reviewed = suggestions.filter((item) => item.status !== "pending");

  return (
    <section className="page-section">
      <div className="section-toolbar section-toolbar--compact">
        <div className="section-toolbar__actions">
          <span className={`status-badge${config?.hasApiKey ? " status-badge--primary" : ""}`}>
            {config?.hasApiKey ? t("ai.keyConfigured") : t("ai.keyMissing")}
          </span>
          <button className="btn btn--tonal btn--compact" type="button" onClick={() => setShowConfig((value) => !value)}>
            <Icon name="settings" size={15} />
            {t("ai.configure")}
          </button>
        </div>
      </div>

      {showConfig && (
        <div className="settings-card settings-card--wide" style={{ marginBottom: 16 }}>
          <div className="settings-card__head">
            <span className="settings-card__icon settings-card__icon--tertiary">
              <Icon name="sparkles" size={20} />
            </span>
            <div>
              <h2>{t("ai.providerTitle")}</h2>
              <p>{t("ai.providerBody")}</p>
            </div>
          </div>
          <label className="field"><span>{t("ai.classificationRules")}</span><textarea value={rules} maxLength={4000} onChange={e => setRules(e.target.value)} rows={3} /></label>
          <label className="mail-toggle">
            <input
              type="checkbox"
              checked={config?.autoClassifyEmail ?? false}
              onChange={(event) => setConfig(config ? { ...config, autoClassifyEmail: event.currentTarget.checked } : config)}
            />
            <span><strong>{t("ai.autoClassify")}</strong><br />{t("ai.autoClassifyHelp")}</span>
          </label>
          <div className="ai-config-grid">
            <label className="field"><span>{t("ai.temperature")}</span><input type="number" min="0" max="2" step="0.1" value={temperature} onChange={e => setTemperature(Number(e.target.value))} /></label>
            <label className="field"><span>{t("ai.timeout")}</span><input type="number" min="5" max="300" value={timeoutSeconds} onChange={e => setTimeoutSeconds(Number(e.target.value))} /></label>
            <label className="field"><span>{t("ai.retries")}</span><input type="number" min="0" max="3" value={maxRetries} onChange={e => setMaxRetries(Number(e.target.value))} /></label>
          </div>
          <div className="ai-config-grid">
            <label className="field">
              <span>{t("ai.baseUrl")}</span>
              <input value={baseUrl} onChange={(event) => setBaseUrl(event.target.value)} spellCheck={false} />
            </label>
            <label className="field">
              <span>{t("ai.model")}</span>
              <input value={model} onChange={(event) => setModel(event.target.value)} spellCheck={false} />
            </label>
            <label className="field">
              <span>{t("ai.apiKey")}</span>
              <input
                type="password"
                value={apiKey}
                onChange={(event) => setApiKey(event.target.value)}
                placeholder={config?.hasApiKey ? t("ai.apiKeyKeep") : ""}
                spellCheck={false}
              />
            </label>
          </div>
          <button
            className="btn btn--filled btn--compact"
            type="button"
            onClick={() => void saveConfig()}
            disabled={busy || !baseUrl.trim() || !model.trim()}
          >
            {t("ai.saveConfig")}
          </button>
        </div>
      )}



      <div className="ai-section-head">
        <h3>{t("ai.cachedMail")}</h3>
        <span className="status-badge">{cachedMail.length}</span>
      </div>
      {cachedMail.length === 0 ? (
        <p className="rail-muted">{t("ai.noCachedMail")}</p>
      ) : (
        <div className="ai-mail-list">
          {cachedMail.map((email) => (
            <div key={email.uid} className="ai-mail-row">
              <Icon name="mail" size={15} />
              <div>
                <strong>{email.subject || t("settings.mailNoSubject")}</strong>
                <p>
                  {email.from}
                  {email.receivedAt ? ` · ${new Date(email.receivedAt).toLocaleString()}` : ""}
                </p>
              </div>
              <button
                className="btn btn--tonal btn--compact"
                type="button"
                onClick={() => void analyzeEmail(email)}
                disabled={busy || !email.hasBody}
              >
                {email.hasBody ? t("ai.analyzeEmail") : email.fetchStatus === "message_size_limit" ? t("ai.mailTooLarge") : t("ai.noBody")}
              </button>
            </div>
          ))}
        </div>
      )}

      <div className="ai-analyze-card">
        <div className="ai-analyze-head">
          <div>
            <h3>{t("ai.analyzeTitle")}</h3>
            <p>{t("ai.analyzeBody")}</p>
          </div>
          <button
            className="btn btn--filled"
            type="button"
            onClick={() => void analyze()}
            disabled={busy || !text.trim()}
          >
            <Icon name="sparkles" size={16} />
            {busy ? t("ai.analyzing") : t("ai.analyze")}
          </button>
        </div>
        <textarea
          value={text}
          onChange={(event) => setText(event.target.value)}
          rows={5}
          placeholder={t("ai.textPlaceholder")}
          maxLength={20000}
        />
      </div>

      <div className="ai-section-head">
        <h3>{t("ai.pending")}</h3>
        <span className="status-badge">{pending.length}</span>
      </div>
      {pending.length === 0 ? (
        <p className="rail-muted">{t("ai.noPending")}</p>
      ) : (
        <div className="ai-suggestion-grid">
          {pending.map((suggestion) => {
            const visible = localized(suggestion, language);
            const current = edit?.id === suggestion.id ? edit : null;
            return (
            <article key={suggestion.id} className="ai-suggestion-card">
              <div className="ai-suggestion-head">
                <strong>{visible.title}</strong>
                <span className="status-badge">{Math.round(suggestion.confidence * 100)}%</span>
              </div>
              {visible.importance && <p>{t("ai.importance")}: {t(visible.importance === "high" ? "ai.high" : visible.importance === "low" ? "ai.low" : "ai.medium")}</p>}
              <p>{formatRange(suggestion.startAt, suggestion.endAt, locale)}</p>
              {visible.location && <p className="rail-muted">{visible.location}</p>}
              {visible.description && <p className="ai-suggestion-body">{visible.description}</p>}
              {current && <div>
                {(["title", "location", "description", "startAt", "endAt"] as const).map(field => <label className="field" key={field}><span>{t(field === "title" ? "ai.editTitle" : field === "location" ? "ai.editLocation" : field === "description" ? "ai.editDescription" : field === "startAt" ? "ai.editStart" : "ai.editEnd")}</span><input value={current[field]} onChange={e => setEdit({ ...current, [field]: e.target.value })} /></label>)}
                <p className="rail-muted">{t("ai.editTimeHelp")}</p>
              </div>}
              <div className="ai-suggestion-actions">
                <button className="btn btn--text btn--compact" type="button" disabled={busy} onClick={() => setEdit(current ? null : { id: suggestion.id, title: visible.title, description: visible.description, location: visible.location, startAt: suggestion.startAt, endAt: suggestion.endAt })}>{current ? t("common.cancel") : t("ai.edit")}</button>
                <button className="btn btn--filled btn--compact" type="button" onClick={() => void accept(suggestion)} disabled={busy}>
                  {t("ai.accept")}
                </button>
                <button className="btn btn--text btn--compact" type="button" onClick={() => void reject(suggestion)} disabled={busy}>
                  {t("ai.reject")}
                </button>
              </div>
            </article>
          ); })}
        </div>
      )}

      {classifications.length > 0 && <><div className="ai-section-head"><h3>{t("ai.classifications")}</h3></div><div className="ai-reviewed-list">{classifications.map(item => {
        const email = item.sourceRef ? cachedMail.find(mail => mail.uid === item.sourceRef) : undefined;
        return <div className="ai-reviewed-row" key={item.id}><span className="status-badge">{t(item.importance === "high" ? "ai.high" : item.importance === "low" ? "ai.low" : "ai.medium")}</span><div><strong>{item.sourceKind === "email" ? (email?.subject || t("ai.classificationSourceUnavailable")) : t("ai.classificationTextSource")}</strong><p>{language === "zh" ? item.reasonZh : item.reasonEn}</p></div><small>{new Date(item.createdAt).toLocaleString(locale)}</small></div>;
      })}</div></>}

      {reviewed.length > 0 && (
        <>
          <div className="ai-section-head">
            <h3>{t("ai.reviewed")}</h3>
          </div>
          <div className="ai-reviewed-list">
            {reviewed.map((suggestion) => (
              <div key={suggestion.id} className="ai-reviewed-row">
                <Icon name={suggestion.status === "accepted" ? "check" : "close"} size={15} />
                <div>
                  <strong>{localized(suggestion, language).title}</strong>
                  <p>{formatRange(suggestion.startAt, suggestion.endAt, locale)}</p>
                </div>
                <span className="status-badge">
                  {suggestion.status === "accepted" ? t("ai.statusAccepted") : t("ai.statusRejected")}
                </span>
              </div>
            ))}
          </div>
        </>
      )}

      <div className="ai-section-head">
        <h3>{t("ai.auditTitle")}</h3>
        <span className="rail-muted">{t("ai.auditBody")}</span>
      </div>
      {runs.length === 0 ? (
        <p className="rail-muted">{t("ai.noRuns")}</p>
      ) : (
        <div className="ai-run-list">
          {runs.map((run) => (
            <div key={run.id} className="ai-run-row">
              <span className={`status-badge${run.status === "success" ? " status-badge--primary" : ""}`}>
                {run.status}
              </span>
              <span>{run.model}</span>
              <code>{run.promptSha256.slice(0, 12)}</code>
              <small>{new Date(run.createdAt).toLocaleString()}</small>
            </div>
          ))}
        </div>
      )}

      {notice && <p className="form-success">{notice}</p>}
      {error && (
        <p className="form-error" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}
