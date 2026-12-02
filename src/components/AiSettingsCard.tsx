import { useEffect, useState } from "react";
import { Icon } from "./Icon";
import { M3NumberInput } from "./M3NumberInput";
import { M3Switch } from "./M3Switch";
import { useAppInfo } from "../hooks/useAppInfo";
import { usePreferences } from "../i18n";
import { errorMessage } from "../services/tauri";
import { winApi } from "../services/windowsApi";
import type { AiConfig } from "../types";

export function AiSettingsCard() {
  const { info } = useAppInfo();
  const { t } = usePreferences();
  const [config, setConfig] = useState<AiConfig | null>(null);
  const [baseUrl, setBaseUrl] = useState("");
  const [model, setModel] = useState("");
  const [apiKey, setApiKey] = useState("");
  const [rules, setRules] = useState("");
  const [temperature, setTemperature] = useState(0.1);
  const [timeoutSeconds, setTimeoutSeconds] = useState(60);
  const [maxRetries, setMaxRetries] = useState(0);
  const [filePurpose, setFilePurpose] = useState("");
  const [multimodalModel, setMultimodalModel] = useState(false);
  const [autoClassifyEmail, setAutoClassifyEmail] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    if (info?.platform !== "windows") return;
    let active = true;
    void winApi
      .getAiConfig()
      .then((next) => {
        if (!active) return;
        setConfig(next);
        setBaseUrl(next.baseUrl);
        setModel(next.model);
        setRules(next.classificationRules);
        setTemperature(next.temperature);
        setTimeoutSeconds(next.timeoutSeconds);
        setMaxRetries(next.maxRetries);
        setFilePurpose(next.filePurpose ?? "");
        setMultimodalModel(next.multimodalModel ?? false);
        setAutoClassifyEmail(next.autoClassifyEmail ?? false);
      })
      .catch((cause) => {
        if (active) setError(errorMessage(cause));
      });
    return () => {
      active = false;
    };
  }, [info?.platform]);

  if (info?.platform !== "windows") return null;

  const saveConfig = async () => {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const saved = await winApi.setAiConfig({
        baseUrl,
        model,
        apiKey: apiKey.trim() ? apiKey.trim() : null,
        classificationRules: rules,
        temperature,
        timeoutSeconds,
        maxRetries,
        autoClassifyEmail,
        filePurpose,
        multimodalModel,
      });
      setConfig(saved);
      setApiKey("");
      setNotice(t("ai.configSaved"));
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="settings-card settings-card--wide">
      <div className="settings-card__head">
        <span className="settings-card__icon settings-card__icon--tertiary">
          <Icon name="sparkles" size={20} />
        </span>
        <div className="settings-card__title-wrap">
          <h2>{t("ai.providerTitle")}</h2>
          <p>{t("ai.providerBody")}</p>
        </div>
        <span className={`status-badge${config?.hasApiKey ? " status-badge--primary" : ""}`}>
          {config?.hasApiKey ? t("ai.keyConfigured") : t("ai.keyMissing")}
        </span>
      </div>

      <div className="ai-settings-stack">
        <div className="ai-config-grid ai-config-grid--two">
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
          <label className="field">
            <span>{t("ai.filePurpose")}</span>
            <input
              value={filePurpose}
              onChange={(event) => setFilePurpose(event.target.value)}
              placeholder="user_data"
              maxLength={64}
              spellCheck={false}
            />
          </label>
        </div>

        <div
          className="ai-settings-toggle"
          onClick={() => setMultimodalModel((prev) => !prev)}
        >
          <span>
            <strong>{t("ai.multimodalModel")}</strong>
            <small>{t("ai.multimodalHelp")}</small>
          </span>
          <M3Switch
            checked={multimodalModel}
            label={t("ai.multimodalModel")}
            onChange={setMultimodalModel}
          />
        </div>

        <div className="ai-config-grid">
          <label className="field">
            <span>{t("ai.temperature")}</span>
            <M3NumberInput
              min={0}
              max={2}
              step={0.1}
              value={temperature}
              onValueChange={(next) => setTemperature(Number(next))}
            />
          </label>
          <label className="field">
            <span>{t("ai.timeout")}</span>
            <M3NumberInput
              min={5}
              max={300}
              value={timeoutSeconds}
              onValueChange={(next) => setTimeoutSeconds(Number(next))}
            />
          </label>
          <label className="field">
            <span>{t("ai.retries")}</span>
            <M3NumberInput
              min={0}
              max={3}
              value={maxRetries}
              onValueChange={(next) => setMaxRetries(Number(next))}
            />
          </label>
        </div>

        <label className="field">
          <span>{t("ai.classificationRules")}</span>
          <textarea
            className="field-textarea"
            value={rules}
            maxLength={4000}
            onChange={(event) => setRules(event.target.value)}
            rows={3}
          />
        </label>

        <div
          className="ai-settings-toggle"
          onClick={() => setAutoClassifyEmail((prev) => !prev)}
        >
          <span>
            <strong>{t("ai.autoClassify")}</strong>
            <small>{t("ai.autoClassifyHelp")}</small>
          </span>
          <M3Switch
            checked={autoClassifyEmail}
            label={t("ai.autoClassify")}
            onChange={setAutoClassifyEmail}
          />
        </div>

        <div className="ai-settings-footer">
          <button
            className="btn btn--filled"
            type="button"
            onClick={() => void saveConfig()}
            disabled={busy || !baseUrl.trim() || !model.trim() || !filePurpose.trim() || !multimodalModel}
          >
            <Icon name="check" size={16} />
            {t("ai.saveConfig")}
          </button>
        </div>
      </div>

      {notice && (
        <div className="course-notice" role="status" style={{ marginTop: 12 }}>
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
        <p className="form-error" role="alert" style={{ marginTop: 12 }}>
          {error}
        </p>
      )}
    </section>
  );
}
