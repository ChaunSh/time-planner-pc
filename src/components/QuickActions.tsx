import { Icon } from "./Icon";
import { DesktopWidgetControls } from "@platform";
import { usePreferences } from "../i18n";

/** Widget, theme and language controls live at the bottom of the sidebar. */
export function QuickActions() {
  const { t, language, setLanguage, resolvedTheme, setThemeMode } = usePreferences();

  return (
    <div className="quick-actions">
      <DesktopWidgetControls />
      <button
        type="button"
        className="icon-button"
        onClick={() => setThemeMode(resolvedTheme === "dark" ? "light" : "dark")}
        aria-label={resolvedTheme === "dark" ? t("settings.light") : t("settings.dark")}
        title={resolvedTheme === "dark" ? t("settings.light") : t("settings.dark")}
      >
        <Icon name={resolvedTheme === "dark" ? "moon" : "sun"} size={20} />
      </button>
      <button
        type="button"
        className="icon-button"
        onClick={() => setLanguage(language === "zh" ? "en" : "zh")}
        aria-label={t("settings.language")}
        title={t("settings.language")}
      >
        <Icon name="globe" size={19} />
      </button>
    </div>
  );
}
