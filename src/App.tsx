import { lazy, Suspense, useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { resolveActiveSemester } from "./calendar/date";
import { MobileNav, Sidebar } from "./components/Sidebar";
import { SemesterDialog } from "./components/SemesterDialog";
import { CalendarPage } from "./pages/CalendarPage";
import { useDashboard } from "./hooks/useDashboard";
import { usePreferences } from "./i18n";
import { api } from "./services/tauri";
import { AiWorkspace, PlatformTitleBar, PlatformWidgetBridge } from "@platform";
import type { CreateSemesterInput, PageId, Semester } from "./types";
import type { SettingsTab } from "./pages/SettingsPage";

const CanvasPage = lazy(() =>
  import("./pages/CanvasPage").then((mod) => ({ default: mod.CanvasPage })),
);
const CoursesPage = lazy(() =>
  import("./pages/CoursesPage").then((mod) => ({ default: mod.CoursesPage })),
);
const SemestersPage = lazy(() =>
  import("./pages/SemestersPage").then((mod) => ({ default: mod.SemestersPage })),
);
const SettingsPage = lazy(() =>
  import("./pages/SettingsPage").then((mod) => ({ default: mod.SettingsPage })),
);
const SemesterDatesDialog = lazy(() =>
  import("./components/SemesterDatesDialog").then((mod) => ({ default: mod.SemesterDatesDialog })),
);

function App() {
  const { t, language } = usePreferences();
  const { dashboard, loading, error, refresh, createSemester } = useDashboard();
  const [page, setPage] = useState<PageId>("calendar");
  const [settingsTab, setSettingsTab] = useState<SettingsTab>("general");
  const [semesterDialogOpen, setSemesterDialogOpen] = useState(false);
  const [editingSemester, setEditingSemester] = useState<Semester | null>(null);
  const [datesSemester, setDatesSemester] = useState<Semester | null>(null);
  const [widgetDate, setWidgetDate] = useState<Date | null>(null);

  const semester = useMemo(() => resolveActiveSemester(dashboard), [dashboard]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    void listen("canvas-feed-synced", () => {
      void refresh();
    })
      .then((stop) => {
        if (disposed) stop();
        else unlisten = stop;
      })
      .catch(() => {
        // Event subscriptions may be unavailable outside the Tauri runtime.
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [refresh]);

  const ensureSemesterForPdf = useCallback(
    async (input: CreateSemesterInput) => {
      const saved = await createSemester(input);
      setEditingSemester(saved);
      return saved;
    },
    [createSemester],
  );

  const openSemesterDialog = useCallback((target: Semester | null = null) => {
    setEditingSemester(target);
    setSemesterDialogOpen(true);
  }, []);

  const closeSemesterDialog = useCallback(() => {
    setSemesterDialogOpen(false);
    setEditingSemester(null);
  }, []);

  const handleSemesterSave = useCallback(
    async (input: CreateSemesterInput) => {
      if (editingSemester) {
        await api.updateSemester({ ...input, id: editingSemester.id });
        await refresh();
      } else {
        await createSemester(input);
      }
    },
    [editingSemester, createSemester, refresh],
  );

  const activateSemester = useCallback(
    async (target: Semester) => {
      await api.setActiveSemester(target.id);
      await refresh();
    },
    [refresh],
  );

  const archiveSemester = useCallback(
    async (target: Semester, archived: boolean) => {
      await api.setSemesterArchived(target.id, archived);
      await refresh();
    },
    [refresh],
  );

  const deleteSemester = useCallback(
    async (target: Semester) => {
      await api.deleteSemester(target.id);
      await refresh();
    },
    [refresh],
  );

  const handleRetry = useCallback(() => {
    void refresh();
  }, [refresh]);

  const handleWidgetDateHandled = useCallback(() => {
    setWidgetDate(null);
  }, []);

  const handleCreateSemesterClick = useCallback(() => {
    openSemesterDialog(null);
  }, [openSemesterDialog]);

  const handleAddCourseClick = useCallback(() => {
    setPage("courses");
  }, []);

  const handleOpenWidgetDate = useCallback((date: Date) => {
    setWidgetDate(date);
    setPage("calendar");
  }, []);

  const openSettingsTab = useCallback((tab: SettingsTab) => {
    setSettingsTab(tab);
    setPage("settings");
  }, []);

  return (
    <div className="app-window">
      <PlatformTitleBar semesterName={semester?.name ?? null} />
      <div className="app-shell">
        <Sidebar page={page} onNavigate={setPage} />

        <div className="app-main">
          {error && dashboard && (
            <div className="banner banner--error" role="alert">
              <span>{t("errors.dashboardLoad")}</span>
              <code>{error}</code>
              <button className="btn btn--text btn--compact" type="button" onClick={handleRetry}>
                {t("common.retry")}
              </button>
            </div>
          )}

          <main
            className={`page-content${page === "calendar" ? " page-content--calendar" : ""}${page === "courses" ? " page-content--courses" : ""}`}
            key={page}
          >
            {page === "calendar" && (
              <CalendarPage
                widgetDate={widgetDate}
                onWidgetDateHandled={handleWidgetDateHandled}
                dashboard={dashboard}
                loading={loading}
                error={error}
                onRetry={handleRetry}
                onCreateSemester={handleCreateSemesterClick}
                onAddCourse={handleAddCourseClick}
              />
            )}
            <Suspense fallback={null}>
              {page === "courses" && (
                <CoursesPage
                  dashboard={dashboard}
                  onRefresh={refresh}
                  onCreateSemester={handleCreateSemesterClick}
                />
              )}
              {page === "canvas" && (
                <CanvasPage
                  onRefresh={refresh}
                  onOpenCanvasSettings={() => openSettingsTab("canvas")}
                />
              )}
              {page === "semesters" && (
                <SemestersPage
                  semesters={dashboard?.semesters ?? []}
                  activeSemesterId={dashboard?.activeSemesterId ?? null}
                  loading={loading}
                  onCreate={handleCreateSemesterClick}
                  onEdit={openSemesterDialog}
                  onActivate={activateSemester}
                  onArchive={archiveSemester}
                  onDelete={deleteSemester}
                  onDates={setDatesSemester}
                />
              )}
              {page === "ai" && (
                <AiWorkspace
                  onRefresh={refresh}
                  onOpenSettings={() => openSettingsTab("ai")}
                />
              )}
              {page === "settings" && (
                <SettingsPage initialTab={settingsTab} onRefresh={refresh} />
              )}
            </Suspense>
          </main>

          <MobileNav page={page} onNavigate={setPage} />
        </div>

        <PlatformWidgetBridge
          activeSemesterId={dashboard?.activeSemesterId ?? null}
          language={language}
          onOpenDate={handleOpenWidgetDate}
        />

        {datesSemester && (
          <Suspense fallback={null}>
            <SemesterDatesDialog
              open={Boolean(datesSemester)}
              semester={datesSemester}
              onClose={() => setDatesSemester(null)}
              onSaved={handleRetry}
            />
          </Suspense>
        )}

        <SemesterDialog
          open={semesterDialogOpen}
          semester={editingSemester}
          onClose={closeSemesterDialog}
          onSave={handleSemesterSave}
          onRefresh={refresh}
          onEnsureSemester={ensureSemesterForPdf}
        />
      </div>
    </div>
  );
}

export default App;
