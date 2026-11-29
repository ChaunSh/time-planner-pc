import { useEffect, useState } from "react";
import { Icon } from "../components/Icon";
import { useAppInfo } from "../hooks/useAppInfo";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import type { ActivitySuggestion, AiConfig, AiRun, CachedMailSummary } from "../types";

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

export function AiPage({ onRefresh }: { onRefresh: () => Promise<void> | void }) {
  const { info } = useAppInfo();
  const { language, t } = usePreferences();
  const locale = language === "zh" ? "zh-CN" : "en-US";
  const [config, setConfig] = useState<AiConfig | null>(null);
  const [showConfig, setShowConfig] = useState(false);
  const [baseUrl, setBaseUrl] = useState("");
  const [model, setModel] = useState("");
  const [apiKey, setApiKey] = useState("");
  const [text, setText] = useState("");
  const [suggestions, setSuggestions] = useState<ActivitySuggestion[]>([]);
  const [runs, setRuns] = useState<AiRun[]>([]);
  const [cachedMail, setCachedMail] = useState<CachedMailSummary[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const load = async () => {
    try {
      const [nextConfig, nextSuggestions, nextRuns] = await Promise.all([
        api.getAiConfig(),
        api.listActivitySuggestions(),
        api.listAiRuns(10),
      ]);
      setConfig(nextConfig);
      setBaseUrl(nextConfig.baseUrl);
      setModel(nextConfig.model);
      setSuggestions(nextSuggestions);
      setRuns(nextRuns);
      void api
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
      const saved = await api.setAiConfig({
        baseUrl,
        model,
        apiKey: apiKey.trim() ? apiKey.trim() : null,
      });
      setConfig(saved);
      setApiKey("");
      setShowConfig(false);
      setNotice(t("ai.configSaved"));
    });

  const analyze = () =>
    run(async () => {
      const result = await api.analyzeText({ text });
      setSuggestions(await api.listActivitySuggestions());
      setRuns(await api.listAiRuns(10));
      setNotice(t("ai.analyzed", { count: result.suggestions.length }));
      if (result.suggestions.length === 0) {
        setText("");
      }
    });

  const analyzeEmail = (email: CachedMailSummary) =>
    run(async () => {
      const result = await api.analyzeCachedEmail(email.uid);
      setSuggestions(await api.listActivitySuggestions());
      setRuns(await api.listAiRuns(10));
      setNotice(t("ai.analyzed", { count: result.suggestions.length }));
    });

  const accept = (suggestion: ActivitySuggestion) =>
    run(async () => {
      await api.acceptActivitySuggestion(suggestion.id);
      setSuggestions(await api.listActivitySuggestions());
      setNotice(t("ai.accepted", { title: suggestion.title }));
      await onRefresh();
    });

  const reject = (suggestion: ActivitySuggestion) =>
    run(async () => {
      await api.rejectActivitySuggestion(suggestion.id);
      setSuggestions(await api.listActivitySuggestions());
      setNotice(t("ai.rejected"));
    });

  const pending = suggestions.filter((item) => item.status === "pending");
  const reviewed = suggestions.filter((item) => item.status !== "pending");

  return (
    <section className="page-section">
      <div className="section-toolbar">
        <div>
          <span className="section-kicker">{t("nav.ai")}</span>
          <h2>{t("ai.title")}</h2>
          <p className="section-subtitle">{t("ai.subtitle")}</p>
        </div>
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
                {email.hasBody ? t("ai.analyzeEmail") : t("ai.noBody")}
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
        <p className="rail-muted">{t("ai.privacyNote")}</p>
      </div>

      <div className="ai-section-head">
        <h3>{t("ai.pending")}</h3>
        <span className="status-badge">{pending.length}</span>
      </div>
      {pending.length === 0 ? (
        <p className="rail-muted">{t("ai.noPending")}</p>
      ) : (
        <div className="ai-suggestion-grid">
          {pending.map((suggestion) => (
            <article key={suggestion.id} className="ai-suggestion-card">
              <div className="ai-suggestion-head">
                <strong>{suggestion.title}</strong>
                <span className="status-badge">{Math.round(suggestion.confidence * 100)}%</span>
              </div>
              <p>{formatRange(suggestion.startAt, suggestion.endAt, locale)}</p>
              {suggestion.location && <p className="rail-muted">{suggestion.location}</p>}
              {suggestion.description && <p className="ai-suggestion-body">{suggestion.description}</p>}
              <div className="ai-suggestion-actions">
                <button className="btn btn--filled btn--compact" type="button" onClick={() => void accept(suggestion)} disabled={busy}>
                  {t("ai.accept")}
                </button>
                <button className="btn btn--text btn--compact" type="button" onClick={() => void reject(suggestion)} disabled={busy}>
                  {t("ai.reject")}
                </button>
              </div>
            </article>
          ))}
        </div>
      )}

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
                  <strong>{suggestion.title}</strong>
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
