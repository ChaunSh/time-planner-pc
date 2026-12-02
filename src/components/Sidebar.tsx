import { Icon, type IconName } from "./Icon";
import { QuickActions } from "./QuickActions";
import { useAppInfo } from "../hooks/useAppInfo";
import { usePreferences } from "../i18n";
import type { PageId } from "../types";

interface SidebarProps {
  page: PageId;
  onNavigate: (page: PageId) => void;
}

const navItems: Array<{
  id: PageId;
  icon: IconName;
  labelKey:
    | "nav.calendar"
    | "nav.courses"
    | "nav.activities"
    | "nav.canvas"
    | "nav.ai"
    | "nav.settings";
}> = [
  { id: "calendar", icon: "calendar", labelKey: "nav.calendar" },
  { id: "courses", icon: "book", labelKey: "nav.courses" },
  { id: "activities", icon: "flag", labelKey: "nav.activities" },
  { id: "canvas", icon: "list-check", labelKey: "nav.canvas" },
  { id: "ai", icon: "sparkles", labelKey: "nav.ai" },
  { id: "settings", icon: "settings", labelKey: "nav.settings" },
];

export function Sidebar({ page, onNavigate }: SidebarProps) {
  const { t } = usePreferences();
  const { info } = useAppInfo();
  const visibleNav = navItems.filter((item) => item.id !== "ai" || info?.platform === "windows");

  return (
    <aside className="sidebar" aria-label={t("app.name")}>
      <div className="sidebar__brand">
        <span className="brand-mark" aria-hidden="true">
          <Icon name="graduation" size={23} />
        </span>
        <span className="brand-copy">
          <strong>{t("app.name")}</strong>
          <small>{t("app.tagline")}</small>
        </span>
      </div>

      <nav className="sidebar__nav">
        {visibleNav.map((item) => {
          const label = item.id === "ai"
            ? t(info?.platform === "windows" ? "nav.emailParsing" : "nav.aiResults")
            : t(item.labelKey);
          return (
            <button
              key={item.id}
              type="button"
              className={`nav-item${page === item.id ? " is-active" : ""}`}
              aria-current={page === item.id ? "page" : undefined}
              title={label}
              onClick={() => onNavigate(item.id)}
            >
              <Icon name={item.icon} size={20} />
              <span>{label}</span>
            </button>
          );
        })}
      </nav>

      <div className="sidebar__spacer" />

      <QuickActions />
    </aside>
  );
}

export function MobileNav({ page, onNavigate }: { page: PageId; onNavigate: (page: PageId) => void }) {
  const { t } = usePreferences();
  const { info } = useAppInfo();
  // M3E navigation bars carry three to five top-level destinations.
  // Android has no email/AI parsing tab, so all five core workspaces
  // (Calendar, Courses, Activities, To Do, Settings) fit cleanly in the bar.
  const isWindows = info?.platform === "windows";
  const visibleNav = navItems
    .filter((item) => item.id !== "ai" || isWindows)
    .slice(0, 5);
  return (
    <nav className="mobile-nav" aria-label={t("app.name")}>
      {visibleNav.map((item) => (
        <button
          key={item.id}
          type="button"
          className={`mobile-nav__item${page === item.id ? " is-active" : ""}`}
          onClick={() => onNavigate(item.id)}
          aria-current={page === item.id ? "page" : undefined}
        >
          <Icon name={item.icon} size={21} />
          <span>
            {item.id === "ai"
              ? t(info?.platform === "windows" ? "nav.emailParsing" : "nav.aiResults")
              : t(item.labelKey)}
          </span>
        </button>
      ))}
    </nav>
  );
}
