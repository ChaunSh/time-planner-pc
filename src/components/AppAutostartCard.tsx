import { useEffect, useState } from "react";
import { Icon } from "./Icon";
import { usePreferences } from "../i18n";
import { errorMessage } from "../services/tauri";
import { winApi } from "../services/windowsApi";

export function AppAutostartCard() {
  const { t } = usePreferences();
  const [enabled, setEnabled] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    void winApi
      .appAutostartStatus()
      .then((value) => {
        if (active) setEnabled(value);
      })
      .catch((cause) => {
        if (active) {
          setEnabled(false);
          setError(errorMessage(cause));
        }
      });
    return () => {
      active = false;
    };
  }, []);

  const toggle = async () => {
    if (busy || enabled === null) return;
    setBusy(true);
    setError(null);
    try {
      const next = await winApi.setAppAutostart(!enabled);
      setEnabled(next);
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="settings-card settings-card--wide">
      <div className="settings-card__head settings-card__head--inline">
        <span className="settings-card__icon">
          <Icon name="monitor" size={20} />
        </span>
        <div className="settings-card__title-wrap">
          <h2>{t("settings.appAutostartTitle")}</h2>
          <p>{t("settings.appAutostartBody")}</p>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={enabled === true}
          aria-label={t("settings.appAutostartTitle")}
          disabled={busy || enabled === null}
          className={`m3-switch${enabled === true ? " is-checked" : ""}`}
          onClick={() => void toggle()}
        >
          <span className="m3-switch__thumb">
            {enabled === true && <Icon name="check" size={12} />}
          </span>
        </button>
      </div>
      {error && (
        <p className="form-error" role="alert" style={{ marginTop: 12 }}>
          {error}
        </p>
      )}
    </section>
  );
}
