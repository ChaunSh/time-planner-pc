import { useEffect, useState } from "react";
import { Icon } from "./Icon";
import { M3Switch } from "./M3Switch";
import { useAppInfo } from "../hooks/useAppInfo";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import type { ReminderSettings } from "../types";

const PRESET_LEAD_MINUTES = [0, 5, 10, 15, 30, 60];

const DEFAULT_SETTINGS: ReminderSettings = {
  enabled: true,
  leadMinutes: [15],
  keepAliveService: true,
};

export function ReminderSettingsCard() {
  const { info } = useAppInfo();
  const { language, t } = usePreferences();
  const isAndroid = info?.platform === "android";

  const [settings, setSettings] = useState<ReminderSettings>(DEFAULT_SETTINGS);
  const [hasPermission, setHasPermission] = useState(true);
  const [customInput, setCustomInput] = useState("");
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    void (async () => {
      try {
        const [loaded, perm] = await Promise.all([
          api.getReminderSettings(),
          api.notificationPermissionStatus().catch(() => true),
        ]);
        if (cancelled) return;
        setSettings(loaded);
        setHasPermission(perm);
      } catch (cause) {
        if (!cancelled) setError(errorMessage(cause));
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  const persist = async (next: ReminderSettings) => {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const saved = await api.setReminderSettings(next);
      setSettings(saved);
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  };

  const toggleLeadMinute = (minutes: number) => {
    const exists = settings.leadMinutes.includes(minutes);
    const nextList = exists
      ? settings.leadMinutes.filter((item) => item !== minutes)
      : [...settings.leadMinutes, minutes].sort((a, b) => a - b);
    void persist({ ...settings, leadMinutes: nextList });
  };

  const addCustomLead = () => {
    const parsed = Number.parseInt(customInput.trim(), 10);
    if (!Number.isFinite(parsed) || parsed < 0 || parsed > 1440) return;
    setCustomInput("");
    if (settings.leadMinutes.includes(parsed)) return;
    const nextList = [...settings.leadMinutes, parsed].sort((a, b) => a - b);
    void persist({ ...settings, leadMinutes: nextList });
  };

  const requestPermission = async () => {
    setBusy(true);
    setError(null);
    try {
      const granted = await api.requestNotificationPermission();
      setHasPermission(granted);
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  };

  const sendTest = async () => {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const ok = await api.sendTestNotification(language);
      if (ok) {
        setNotice(t("settings.remindersTestSent"));
      } else {
        setError(t("settings.remindersTestFailed"));
      }
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  };

  const formatLeadLabel = (minutes: number) =>
    minutes <= 0
      ? t("settings.remindersAtStart")
      : t("settings.remindersMinutesBefore", { minutes });

  const customLeads = settings.leadMinutes.filter((m) => !PRESET_LEAD_MINUTES.includes(m));

  return (
    <section className="settings-card settings-card--wide">
      <div className="settings-card__head">
        <span className="settings-card__icon settings-card__icon--secondary">
          <Icon name="bell" size={20} />
        </span>
        <div>
          <h2>{t("settings.remindersTitle")}</h2>
          <p>{t("settings.remindersBody")}</p>
        </div>
      </div>

      {isAndroid && !hasPermission && (
        <div className="reminder-permission-banner" role="status">
          <span>{t("settings.remindersPermissionMissing")}</span>
          <button
            type="button"
            className="btn btn--filled btn--compact"
            onClick={() => void requestPermission()}
            disabled={busy}
          >
            {t("settings.remindersGrantPermission")}
          </button>
        </div>
      )}

      <div className="ai-settings-stack">
        <div
          className="ai-settings-toggle"
          onClick={() => {
            if (!busy) void persist({ ...settings, enabled: !settings.enabled });
          }}
        >
          <span>
            <strong>{t("settings.remindersEnable")}</strong>
          </span>
          <M3Switch
            checked={settings.enabled}
            disabled={busy}
            label={t("settings.remindersEnable")}
            onChange={(checked) => void persist({ ...settings, enabled: checked })}
          />
        </div>

        <div className="reminder-leads-block">
          <span className="reminder-leads-block__label">{t("settings.remindersLeadTimes")}</span>
          <div className="reminder-lead-chips" role="group" aria-label={t("settings.remindersLeadTimes")}>
            {PRESET_LEAD_MINUTES.map((minutes) => {
              const selected = settings.leadMinutes.includes(minutes);
              return (
                <button
                  key={minutes}
                  type="button"
                  aria-pressed={selected}
                  disabled={busy || !settings.enabled}
                  className={`reminder-chip${selected ? " is-active" : ""}`}
                  onClick={() => toggleLeadMinute(minutes)}
                >
                  {selected && <Icon name="check" size={13} />}
                  <span>{formatLeadLabel(minutes)}</span>
                </button>
              );
            })}
            {customLeads.map((minutes) => (
              <button
                key={`custom-${minutes}`}
                type="button"
                aria-pressed
                disabled={busy || !settings.enabled}
                className="reminder-chip is-active"
                onClick={() => toggleLeadMinute(minutes)}
              >
                <Icon name="check" size={13} />
                <span>{formatLeadLabel(minutes)}</span>
                <Icon name="close" size={12} />
              </button>
            ))}
          </div>

          <div className="reminder-custom-row">
            <input
              type="number"
              min={0}
              max={1440}
              step={1}
              inputMode="numeric"
              value={customInput}
              disabled={busy || !settings.enabled}
              placeholder={t("settings.remindersCustomPlaceholder")}
              onChange={(event) => setCustomInput(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  addCustomLead();
                }
              }}
            />
            <button
              type="button"
              className="btn btn--tonal btn--compact"
              disabled={busy || !settings.enabled || customInput.trim() === ""}
              onClick={addCustomLead}
            >
              <Icon name="plus" size={14} />
              {t("settings.remindersAdd")}
            </button>
          </div>
        </div>

        {isAndroid && (
          <div
            className="ai-settings-toggle"
            onClick={() => {
              if (!busy && settings.enabled) {
                void persist({ ...settings, keepAliveService: !settings.keepAliveService });
              }
            }}
          >
            <span>
              <strong>{t("settings.remindersKeepAlive")}</strong>
              <small>{t("settings.remindersKeepAliveHint")}</small>
            </span>
            <M3Switch
              checked={settings.keepAliveService}
              disabled={busy || !settings.enabled}
              label={t("settings.remindersKeepAlive")}
              onChange={(checked) => void persist({ ...settings, keepAliveService: checked })}
            />
          </div>
        )}

        <div className="reminder-actions">
          <button
            type="button"
            className="btn btn--tonal btn--compact"
            disabled={busy}
            onClick={() => void sendTest()}
          >
            <Icon name="bell" size={15} />
            {t("settings.remindersTest")}
          </button>
        </div>

        {notice && <p className="form-success">{notice}</p>}
        {error && (
          <p className="form-error" role="alert">
            {error}
          </p>
        )}
      </div>
    </section>
  );
}
