import { useEffect, useState } from "react";
import { Icon, type IconName } from "../components/Icon";
import { M3Select } from "../components/M3Select";
import { CanvasImportDialog } from "../components/CanvasImportDialog";
import { LanSettingsCard } from "../components/LanSettingsCard";
import { ReminderSettingsCard } from "../components/ReminderSettingsCard";
import { SemestersPage } from "./SemestersPage";
import {
  PlatformAiSettings,
  PlatformAppAutostart,
  PlatformCanvasFeed,
  PlatformMailSettings,
  PlatformWidgetSettings,
} from "@platform";
import { usePreferences } from "../i18n";
import { useCalendarRange } from "../calendar/calendarRange";
import { useAppInfo } from "../hooks/useAppInfo";
import type { AccentColor, CanvasImportSummary, Semester, ThemeMode } from "../types";

export type SettingsTab = "general" | "semesters" | "widget" | "canvas" | "ai" | "mail" | "lan" | "about";

interface SettingsPageProps {
  initialTab?: SettingsTab;
  onRefresh?: () => Promise<void> | void;
  semesters?: Semester[];
  activeSemesterId?: string | null;
  semestersLoading?: boolean;
  onCreateSemester?: () => void;
  onEditSemester?: (semester: Semester) => void;
  onActivateSemester?: (semester: Semester) => Promise<void>;
  onArchiveSemester?: (semester: Semester, archived: boolean) => Promise<void>;
  onDeleteSemester?: (semester: Semester) => Promise<void>;
  onDatesSemester?: (semester: Semester) => void;
}

const themeOptions: Array<{
  mode: ThemeMode;
  icon: "sun" | "moon" | "monitor";
  key: "settings.light" | "settings.dark" | "settings.system";
}> = [
  { mode: "light", icon: "sun", key: "settings.light" },
  { mode: "dark", icon: "moon", key: "settings.dark" },
  { mode: "system", icon: "monitor", key: "settings.system" },
];

const accentOptions: Array<{
  id: AccentColor;
  key:
    | "settings.accent.indigo"
    | "settings.accent.ocean"
    | "settings.accent.teal"
    | "settings.accent.emerald"
    | "settings.accent.amber"
    | "settings.accent.coral"
    | "settings.accent.rose"
    | "settings.accent.plum";
  primary: string;
  container: string;
}> = [
  { id: "indigo", key: "settings.accent.indigo", primary: "#4f46e5", container: "#e0e7ff" },
  { id: "ocean", key: "settings.accent.ocean", primary: "#0369a1", container: "#d8f1ff" },
  { id: "teal", key: "settings.accent.teal", primary: "#0f766e", container: "#ccfbf1" },
  { id: "emerald", key: "settings.accent.emerald", primary: "#15803d", container: "#dcfce7" },
  { id: "amber", key: "settings.accent.amber", primary: "#b45309", container: "#fef3c7" },
  { id: "coral", key: "settings.accent.coral", primary: "#c2410c", container: "#ffedd5" },
  { id: "rose", key: "settings.accent.rose", primary: "#be123c", container: "#ffe4e6" },
  { id: "plum", key: "settings.accent.plum", primary: "#7c3aed", container: "#ede9fe" },
];

export function SettingsPage({
  initialTab = "general",
  onRefresh,
  semesters = [],
  activeSemesterId = null,
  semestersLoading = false,
  onCreateSemester,
  onEditSemester,
  onActivateSemester,
  onArchiveSemester,
  onDeleteSemester,
  onDatesSemester,
}: SettingsPageProps) {
  const {
    language,
    setLanguage,
    t,
    themeMode,
    setThemeMode,
    resolvedTheme,
    accentColor,
    setAccentColor,
    dynamicPalette,
  } = usePreferences();
  const { info, error } = useAppInfo();
  const [calendarRange, setCalendarRange] = useCalendarRange();
  const [activeTab, setActiveTab] = useState<SettingsTab>(initialTab);
  const [icsDialogOpen, setIcsDialogOpen] = useState(false);
  const [canvasNotice, setCanvasNotice] = useState<string | null>(null);

  const isWindows = info?.platform === "windows";
  const supportsWidget = info?.platform === "windows" || info?.platform === "android";

  const availableAccents = dynamicPalette?.available
    ? [
        {
          id: "dynamic" as const,
          key: "settings.accent.dynamic" as const,
          primary: dynamicPalette[resolvedTheme].primary,
          container: dynamicPalette[resolvedTheme].primaryContainer,
        },
        ...accentOptions,
      ]
    : accentOptions;

  useEffect(() => {
    setActiveTab(initialTab);
  }, [initialTab]);

  useEffect(() => {
    if (!isWindows && (activeTab === "ai" || activeTab === "mail")) {
      setActiveTab("general");
    }
    if (!supportsWidget && activeTab === "widget") {
      setActiveTab("general");
    }
  }, [isWindows, supportsWidget, activeTab]);

  const tabs: Array<{ id: SettingsTab; icon: IconName; label: string }> = [
    { id: "general", icon: "sun", label: t("settings.tabGeneral") },
    { id: "semesters", icon: "graduation", label: t("settings.tabSemesters") },
    ...(supportsWidget
      ? [{ id: "widget" as const, icon: "monitor" as const, label: t("settings.tabWidget") }]
      : []),
    { id: "canvas", icon: "clock", label: t("settings.tabCanvas") },
    ...(isWindows
      ? [
          { id: "ai" as const, icon: "sparkles" as const, label: t("settings.tabAi") },
          { id: "mail" as const, icon: "mail" as const, label: t("settings.tabMail") },
        ]
      : []),
    { id: "lan", icon: "globe", label: t("settings.tabLan") },
    { id: "about", icon: "shield", label: t("settings.tabAbout") },
  ];

  const handleCanvasImported = async (summary: CanvasImportSummary) => {
    setCanvasNotice(t("canvas.imported", { inserted: summary.inserted, updated: summary.updated }));
    await onRefresh?.();
  };

  return (
    <section className="page-section settings-page">
      <nav className="settings-tabs" role="tablist" aria-label={t("nav.settings")}>
        {tabs.map((tab) => {
          const selected = activeTab === tab.id;
          return (
            <button
              key={tab.id}
              type="button"
              role="tab"
              aria-selected={selected}
              className={`settings-tabs__item${selected ? " is-active" : ""}`}
              onClick={() => setActiveTab(tab.id)}
            >
              <Icon name={tab.icon} size={16} />
              <span>{tab.label}</span>
            </button>
          );
        })}
      </nav>

      {activeTab === "general" && (
        <div className="settings-grid" role="tabpanel">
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
              <span className="settings-card__icon">
                <Icon name="sparkles" size={20} />
              </span>
              <div>
                <h2>{t("settings.accentColor")}</h2>
                <p>{t("settings.accentColorBody")}</p>
              </div>
            </div>
            <div className="accent-swatch-grid" role="radiogroup" aria-label={t("settings.accentColor")}>
              {availableAccents.map((option) => {
                const active = accentColor === option.id;
                return (
                  <button
                    key={option.id}
                    type="button"
                    role="radio"
                    aria-checked={active}
                    className={`accent-swatch${active ? " is-active" : ""}`}
                    onClick={() => setAccentColor(option.id)}
                  >
                    <span
                      className="accent-swatch__disc"
                      style={{
                        background: `linear-gradient(135deg, ${option.primary} 0% 52%, ${option.container} 52% 100%)`,
                      }}
                    >
                      {active && (
                        <span className="accent-swatch__check" aria-hidden="true">
                          <Icon name="check" size={14} />
                        </span>
                      )}
                    </span>
                    <span className="accent-swatch__label">{t(option.key)}</span>
                  </button>
                );
              })}
            </div>
          </section>

          <section className="settings-card settings-card--wide">
            <div className="settings-card__head">
              <span className="settings-card__icon settings-card__icon--tertiary">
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
                <M3Select
                  value={String(calendarRange.startHour)}
                  aria-label={t("settings.rangeStart")}
                  onChange={(next) => {
                    const startHour = Number(next);
                    setCalendarRange({ startHour, endHour: Math.max(startHour + 1, calendarRange.endHour) });
                  }}
                  options={Array.from({ length: 24 }, (_, hour) => ({
                    value: String(hour),
                    label: `${String(hour).padStart(2, "0")}:00`,
                  }))}
                />
              </label>
              <label className="field">
                <span>{t("settings.rangeEnd")}</span>
                <M3Select
                  value={String(calendarRange.endHour)}
                  aria-label={t("settings.rangeEnd")}
                  onChange={(next) => {
                    const endHour = Number(next);
                    setCalendarRange({ startHour: Math.min(calendarRange.startHour, endHour - 1), endHour });
                  }}
                  options={Array.from({ length: 24 }, (_, index) => index + 1).map((hour) => ({
                    value: String(hour),
                    label: `${String(hour).padStart(2, "0")}:00`,
                  }))}
                />
              </label>
            </div>
            <p className="rail-muted" style={{ marginTop: 10 }}>
              {t("settings.calendarRangeHint")}
            </p>
          </section>

          <ReminderSettingsCard />

          {isWindows && <PlatformAppAutostart />}
        </div>
      )}

      {activeTab === "semesters" && (
        <div className="settings-stack" role="tabpanel">
          <SemestersPage
            semesters={semesters}
            activeSemesterId={activeSemesterId}
            loading={semestersLoading}
            onCreate={() => onCreateSemester?.()}
            onEdit={(semester) => onEditSemester?.(semester)}
            onActivate={(semester) => onActivateSemester?.(semester) ?? Promise.resolve()}
            onArchive={(semester, archived) =>
              onArchiveSemester?.(semester, archived) ?? Promise.resolve()
            }
            onDelete={(semester) => onDeleteSemester?.(semester) ?? Promise.resolve()}
            onDates={(semester) => onDatesSemester?.(semester)}
          />
        </div>
      )}

      {activeTab === "widget" && supportsWidget && (
        <div className="settings-stack" role="tabpanel">
          <PlatformWidgetSettings />
        </div>
      )}

      {activeTab === "canvas" && (
        <div className="settings-stack" role="tabpanel">
          <PlatformCanvasFeed onSynced={() => void onRefresh?.()} />

          <section className="settings-card settings-card--wide">
            <div className="settings-card__head settings-card__head--inline">
              <span className="settings-card__icon settings-card__icon--secondary">
                <Icon name="clock" size={20} />
              </span>
              <div className="settings-card__title-wrap">
                <h2>{t("settings.canvasImportTitle")}</h2>
                <p>{t("settings.canvasImportBody")}</p>
              </div>
              <button className="btn btn--tonal" type="button" onClick={() => setIcsDialogOpen(true)}>
                <Icon name="plus" size={16} />
                {t("canvas.importIcs")}
              </button>
            </div>
            {canvasNotice && (
              <div className="course-notice" role="status">
                <Icon name="check" size={18} />
                <span>{canvasNotice}</span>
                <button
                  type="button"
                  className="icon-button icon-button--small"
                  onClick={() => setCanvasNotice(null)}
                  aria-label={t("common.close")}
                >
                  <Icon name="close" size={15} />
                </button>
              </div>
            )}
          </section>
        </div>
      )}

      {activeTab === "ai" && isWindows && (
        <div className="settings-stack" role="tabpanel">
          <PlatformAiSettings />
        </div>
      )}

      {activeTab === "mail" && isWindows && (
        <div className="settings-stack" role="tabpanel">
          <PlatformMailSettings />
        </div>
      )}

      {activeTab === "lan" && (
        <div className="settings-stack" role="tabpanel">
          <LanSettingsCard />
        </div>
      )}

      {activeTab === "about" && (
        <div className="settings-grid" role="tabpanel">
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
                <dd>{info?.version ?? "0.2.0"}</dd>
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
      )}

      <CanvasImportDialog
        open={icsDialogOpen}
        onClose={() => setIcsDialogOpen(false)}
        onImported={(summary) => void handleCanvasImported(summary)}
      />
    </section>
  );
}
