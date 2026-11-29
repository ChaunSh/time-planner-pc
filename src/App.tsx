import { useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { MobileNav, Sidebar } from "./components/Sidebar";
import { TopBar } from "./components/TopBar";
import { SemesterDialog } from "./components/SemesterDialog";
import { SemesterDatesDialog } from "./components/SemesterDatesDialog";
import { CalendarPage } from "./pages/CalendarPage";
import { AiPage } from "./pages/AiPage";
import { CanvasPage } from "./pages/CanvasPage";
import { CoursesPage } from "./pages/CoursesPage";
import { SemestersPage } from "./pages/SemestersPage";
import { SettingsPage } from "./pages/SettingsPage";
import { useDashboard } from "./hooks/useDashboard";
import { useAppInfo } from "./hooks/useAppInfo";
import { usePreferences } from "./i18n";
import { api } from "./services/tauri";
import { updateAndroidWidget } from "./widget/android";
import type { CreateSemesterInput, PageId, Semester } from "./types";

function App() {
  const { t, language } = usePreferences();
  const { info } = useAppInfo();
  const { dashboard, loading, error, refresh, createSemester } = useDashboard();
  const [page, setPage] = useState<PageId>("calendar");
  const [semesterDialogOpen, setSemesterDialogOpen] = useState(false);
  const [editingSemester, setEditingSemester] = useState<Semester | null>(null);
  const [datesSemester, setDatesSemester] = useState<Semester | null>(null);

  const semester = useMemo(() => {
    if (!dashboard) return null;
    return (
      dashboard.semesters.find((item) => item.id === dashboard.activeSemesterId) ??
      dashboard.semesters.find((item) => !item.isArchived) ??
      dashboard.semesters[0] ??
      null
    );
  }, [dashboard]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void listen("canvas-feed-synced", () => {
      void refresh();
    }).then((stop) => {
      unlisten = stop;
    });
    return () => {
      unlisten?.();
    };
  }, [refresh]);

  useEffect(() => {
    if (info?.platform !== "android") return;
    let active = true;
    const locale = language === "zh" ? "zh-CN" : "en-US";
    const update = () => {
      void updateAndroidWidget(locale).catch(() => {
        // The widget snapshot is best-effort; a missing active semester is valid.
      });
    };
    update();
    const timer = setInterval(update, 5 * 60 * 1000);
    return () => {
      active = false;
      clearInterval(timer);
      void active;
    };
  }, [dashboard?.activeSemesterId, info?.platform, language]);

  const handleCreateSemester = async (input: CreateSemesterInput) => {
    await createSemester(input);
  };

  const openSemesterDialog = (target: Semester | null = null) => {
    setEditingSemester(target);
    setSemesterDialogOpen(true);
  };

  const handleSemesterSave = async (input: CreateSemesterInput) => {
    if (editingSemester) {
      await api.updateSemester({ ...input, id: editingSemester.id });
      await refresh();
    } else {
      await handleCreateSemester(input);
    }
  };

  const activateSemester = async (target: Semester) => {
    await api.setActiveSemester(target.id);
    await refresh();
  };

  const archiveSemester = async (target: Semester, archived: boolean) => {
    await api.setSemesterArchived(target.id, archived);
    await refresh();
  };

  const deleteSemester = async (target: Semester) => {
    await api.deleteSemester(target.id);
    await refresh();
  };

  return (
    <div className="app-shell">
      <Sidebar
        page={page}
        onNavigate={setPage}
        semester={semester}
        onNewSemester={() => setSemesterDialogOpen(true)}
      />

      <div className="app-main">
        <TopBar page={page} onOpenSettings={() => setPage("settings")} />

        {error && dashboard && (
          <div className="banner banner--error" role="alert">
            <span>{t("errors.dashboardLoad")}</span>
            <code>{error}</code>
            <button className="btn btn--text btn--compact" type="button" onClick={() => void refresh()}>
              {t("common.retry")}
            </button>
          </div>
        )}

        <main className="page-content" key={page}>
          {page === "calendar" && (
            <CalendarPage
              dashboard={dashboard}
              loading={loading}
              error={error}
              onRetry={() => void refresh()}
              onCreateSemester={() => openSemesterDialog()}
              onAddCourse={() => setPage("courses")}
              onOpenSemesters={() => setPage("semesters")}
            />
          )}
          {page === "courses" && (
            <CoursesPage
              dashboard={dashboard}
              onRefresh={refresh}
              onCreateSemester={() => openSemesterDialog()}
            />
          )}
          {page === "canvas" && <CanvasPage onRefresh={refresh} />}
          {page === "semesters" && (
            <SemestersPage
              semesters={dashboard?.semesters ?? []}
              activeSemesterId={dashboard?.activeSemesterId ?? null}
              loading={loading}
              onCreate={() => openSemesterDialog()}
              onEdit={(target) => openSemesterDialog(target)}
              onActivate={activateSemester}
              onArchive={archiveSemester}
              onDelete={deleteSemester}
              onDates={setDatesSemester}
            />
          )}
          {page === "ai" && <AiPage onRefresh={refresh} />}
          {page === "settings" && <SettingsPage />}
        </main>

        <MobileNav page={page} onNavigate={setPage} />
      </div>

      {datesSemester && (
        <SemesterDatesDialog
          open={Boolean(datesSemester)}
          semester={datesSemester}
          onClose={() => setDatesSemester(null)}
          onSaved={() => void refresh()}
        />
      )}

      <SemesterDialog
        open={semesterDialogOpen}
        semester={editingSemester}
        onClose={() => {
          setSemesterDialogOpen(false);
          setEditingSemester(null);
        }}
        onSave={handleSemesterSave}
      />
    </div>
  );
}

export default App;
