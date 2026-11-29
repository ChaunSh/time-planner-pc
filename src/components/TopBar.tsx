import { Icon, type IconName } from "./Icon";
import { useAppInfo } from "../hooks/useAppInfo";
import { usePreferences } from "../i18n";
import { api } from "../services/tauri";
import type { PageId, ThemeMode } from "../types";

interface TopBarProps {
  page: PageId;
  onOpenSettings: () => void;
}

const pageCopy: Record<PageId, { title: "calendar.title" | "courses.title" | "semesters.title" | "canvas.title" | "ai.title" | "settings.title"; subtitle: "calendar.subtitle" | "courses.subtitle" | "semesters.subtitle" | "canvas.subtitle" | "ai.subtitle" | "settings.subtitle" }> = {
  calendar: { title: "calendar.title", subtitle: "calendar.subtitle" },
  courses: { title: "courses.title", subtitle: "courses.subtitle" },
  semesters: { title: "semesters.title", subtitle: "semesters.subtitle" },
  canvas: { title: "canvas.title", subtitle: "canvas.subtitle" },
  ai: { title: "ai.title", subtitle: "ai.subtitle" },
  settings: { title: "settings.title", subtitle: "settings.subtitle" },
};

const themeOrder: ThemeMode[] = ["light", "dark", "system"];

export function TopBar({ page, onOpenSettings }: TopBarProps) {
  const { t, language, setLanguage, themeMode, resolvedTheme, setThemeMode } = usePreferences();
  const { info } = useAppInfo();
  const copy = pageCopy[page];
  const themeIcon: IconName =
    themeMode === "system" ? "monitor" : resolvedTheme === "dark" ? "moon" : "sun";

  const cycleTheme = () => {
    const index = themeOrder.indexOf(themeMode);
    setThemeMode(themeOrder[(index + 1) % themeOrder.length]);
  };

  return (
    <header className="topbar">
      <div className="topbar__copy">
        <div className="eyebrow">
          <span className="eyebrow__dot" />
          {t("dashboard.setup")}
        </div>
        <h1>{t(copy.title)}</h1>
        <p>{t(copy.subtitle)}</p>
      </div>

      <div className="topbar__actions">
        {info?.platform === "windows" && (
          <button
            type="button"
            className="icon-button"
            onClick={() => void api.toggleDesktopWidget()}
            aria-label={t("widget.toggle")}
            title={t("widget.toggle")}
          >
            <Icon name="monitor" size={19} />
          </button>
        )}
        <button
          type="button"
          className="icon-button"
          onClick={cycleTheme}
          aria-label={`${t("settings.appearance")}: ${t(`settings.${themeMode}`)}`}
          title={`${t("settings.appearance")}: ${t(`settings.${themeMode}`)}`}
        >
          <Icon name={themeIcon} size={20} />
        </button>
        <button
          type="button"
          className="language-button"
          onClick={() => setLanguage(language === "zh" ? "en" : "zh")}
          aria-label={t("settings.language")}
        >
          <Icon name="globe" size={17} />
          <span>{language === "zh" ? "EN" : "中文"}</span>
        </button>
        <button
          type="button"
          className="avatar-button"
          onClick={onOpenSettings}
          aria-label={t("nav.settings")}
        >
          <span>CP</span>
        </button>
      </div>
    </header>
  );
}
