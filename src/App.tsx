import { useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { MobileNav, Sidebar } from "./components/Sidebar";
import { TopBar } from "./components/TopBar";
import { SemesterDialog } from "./components/SemesterDialog";
import { CalendarPage } from "./pages/CalendarPage";
import { CanvasPage } from "./pages/CanvasPage";
import { CoursesPage } from "./pages/CoursesPage";
import { SemestersPage } from "./pages/SemestersPage";
import { SettingsPage } from "./pages/SettingsPage";
import { useDashboard } from "./hooks/useDashboard";
import { usePreferences } from "./i18n";
import type { CreateSemesterInput, PageId } from "./types";

function App() {
  const { t } = usePreferences();
  const { dashboard, loading, error, refresh, createSemester } = useDashboard();
  const [page, setPage] = useState<PageId>("calendar");
  const [semesterDialogOpen, setSemesterDialogOpen] = useState(false);

  const semester = useMemo(() => {
    if (!dashboard) return null;
    return (
      dashboard.semesters.find((item) => item.id === dashboard.activeSemesterId) ??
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

  const handleCreateSemester = async (input: CreateSemesterInput) => {
    await createSemester(input);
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
              onCreateSemester={() => setSemesterDialogOpen(true)}
              onAddCourse={() => setPage("courses")}
              onOpenSemesters={() => setPage("semesters")}
            />
          )}
          {page === "courses" && (
            <CoursesPage
              dashboard={dashboard}
              onRefresh={refresh}
              onCreateSemester={() => setSemesterDialogOpen(true)}
            />
          )}
          {page === "canvas" && <CanvasPage onRefresh={refresh} />}
          {page === "semesters" && (
            <SemestersPage
              semesters={dashboard?.semesters ?? []}
              activeSemesterId={dashboard?.activeSemesterId ?? semester?.id ?? null}
              loading={loading}
              onCreate={() => setSemesterDialogOpen(true)}
            />
          )}
          {page === "settings" && <SettingsPage />}
        </main>

        <MobileNav page={page} onNavigate={setPage} />
      </div>

      <SemesterDialog
        open={semesterDialogOpen}
        onClose={() => setSemesterDialogOpen(false)}
        onCreate={handleCreateSemester}
      />
    </div>
  );
}

export default App;
