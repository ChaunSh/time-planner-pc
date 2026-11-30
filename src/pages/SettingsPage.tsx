import { Icon } from "../components/Icon";
import { LanSettingsCard } from "../components/LanSettingsCard";
import { PlatformMailSettings } from "@platform";
import { usePreferences } from "../i18n";
import { useCalendarRange } from "../calendar/calendarRange";
import { useAppInfo } from "../hooks/useAppInfo";
import type { ThemeMode } from "../types";

const themeOptions: Array<{ mode: ThemeMode; icon: "sun" | "moon" | "monitor"; key: "settings.light" | "settings.dark" | "settings.system" }> = [
  { mode: "light", icon: "sun", key: "settings.light" },
  { mode: "dark", icon: "moon", key: "settings.dark" },
  { mode: "system", icon: "monitor", key: "settings.system" },
];

export function SettingsPage() {
  const { language, setLanguage, t, themeMode, setThemeMode } = usePreferences();
  const { info, error } = useAppInfo();
  const [calendarRange, setCalendarRange] = useCalendarRange();

  return (
    <section className="page-section settings-page">
      <div className="settings-grid">
        <section className="settings-card">
          <div className="settings-card__head">
            <span className="settings-card__icon">
              <Icon name="sun" size={20} />
            </span>
            <div>
              <h2>{t("settings.appearance")}</h2>
              <p>{t("settings.appearanceBody")}</p>
            </div>
          </div>
          <div className="segmented segmented--three" role="radiogroup" aria-label={t("settings.appearance")}>
            {themeOptions.map((option) => (
              <button
                key={option.mode}
                type="button"
                role="radio"
                aria-checked={themeMode === option.mode}
                className={`segmented__item${themeMode === option.mode ? " is-active" : ""}`}
                onClick={() => setThemeMode(option.mode)}
              >
                <Icon name={option.icon} size={17} />
                {t(option.key)}
              </button>
            ))}
          </div>
        </section>

        <section className="settings-card">
          <div className="settings-card__head">
            <span className="settings-card__icon settings-card__icon--secondary">
              <Icon name="clock" size={20} />
            </span>
            <div>
              <h2>{t("settings.calendarRange")}</h2>
              <p>{t("settings.calendarRangeBody")}</p>
            </div>
          </div>
          <div className="field-row">
            <label className="field">
              <span>{t("settings.rangeStart")}</span>
              <select
                value={calendarRange.startHour}
                onChange={(event) => {
                  const startHour = Number(event.target.value);
                  setCalendarRange({ startHour, endHour: Math.max(startHour + 1, calendarRange.endHour) });
                }}
              >
                {Array.from({ length: 24 }, (_, hour) => (
                  <option key={hour} value={hour}>{`${String(hour).padStart(2, "0")}:00`}</option>
                ))}
              </select>
            </label>
            <label className="field">
              <span>{t("settings.rangeEnd")}</span>
              <select
                value={calendarRange.endHour}
                onChange={(event) => setCalendarRange({ ...calendarRange, endHour: Number(event.target.value) })}
              >
                {Array.from({ length: 24 }, (_, index) => index + 1).map((hour) => (
                  <option key={hour} value={hour}>{`${String(hour).padStart(2, "0")}:00`}</option>
                ))}
              </select>
            </label>
          </div>
          <p className="rail-muted">{t("settings.calendarRangeHint")}</p>
        </section>

        <section className="settings-card">
          <div className="settings-card__head">
            <span className="settings-card__icon settings-card__icon--secondary">
              <Icon name="globe" size={20} />
            </span>
            <div>
              <h2>{t("settings.language")}</h2>
              <p>{t("settings.languageBody")}</p>
            </div>
          </div>
          <div className="segmented" role="radiogroup" aria-label={t("settings.language")}>
            <button
              type="button"
              role="radio"
              aria-checked={language === "zh"}
              className={`segmented__item${language === "zh" ? " is-active" : ""}`}
              onClick={() => setLanguage("zh")}
            >
              {t("settings.chinese")}
            </button>
            <button
              type="button"
              role="radio"
              aria-checked={language === "en"}
              className={`segmented__item${language === "en" ? " is-active" : ""}`}
              onClick={() => setLanguage("en")}
            >
              {t("settings.english")}
            </button>
          </div>
        </section>

        <section className="settings-card settings-card--wide">
          <div className="settings-card__head">
            <span className="settings-card__icon settings-card__icon--tertiary">
              <Icon name="database" size={20} />
            </span>
            <div>
              <h2>{t("settings.appInfo")}</h2>
              <p>{t("settings.databaseBody")}</p>
            </div>
          </div>
          <dl className="info-list">
            <div>
              <dt>{t("settings.version")}</dt>
              <dd>{info?.version ?? "0.1.0"}</dd>
            </div>
            <div>
              <dt>{t("settings.platform")}</dt>
              <dd>{info?.platform ?? "—"}</dd>
            </div>
            <div>
              <dt>{t("settings.schema")}</dt>
              <dd>v{info?.schemaVersion ?? "—"}</dd>
            </div>
            <div>
              <dt>{t("settings.database")}</dt>
              <dd>{t("dashboard.localFirst")}</dd>
            </div>
          </dl>
          {error && <p className="form-error">{error}</p>}
        </section>

        <LanSettingsCard />
        <PlatformMailSettings />

        <section className="settings-card settings-card--wide settings-card--privacy">
          <span className="privacy-illustration">
            <Icon name="shield" size={30} />
          </span>
          <div>
            <h2>{t("settings.privacy")}</h2>
            <p>{t("settings.privacyBody")}</p>
            <ul className="check-list">
              <li>
                <Icon name="check" size={16} />
                {t("settings.privacyPoint1")}
              </li>
              <li>
                <Icon name="check" size={16} />
                {t("settings.privacyPoint2")}
              </li>
            </ul>
          </div>
        </section>
      </div>
    </section>
  );
}
