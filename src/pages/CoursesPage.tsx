import { useCallback, useEffect, useMemo, useState, type CSSProperties } from "react";
import { Icon } from "../components/Icon";
import { EmptyState } from "../components/EmptyState";
import { SisImportDialog } from "../components/SisImportDialog";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import type { Course, DashboardState, ImportSummary } from "../types";

interface CoursesPageProps {
  dashboard: DashboardState | null;
  onRefresh: () => Promise<void>;
  onCreateSemester: () => void;
}

function weekdayName(weekday: number, locale: string): string {
  const monday = new Date(2026, 8, 7);
  const date = new Date(monday);
  date.setDate(monday.getDate() + ((weekday - 1 + 7) % 7));
  return new Intl.DateTimeFormat(locale, { weekday: "short" }).format(date);
}

export function CoursesPage({ dashboard, onRefresh, onCreateSemester }: CoursesPageProps) {
  const { language, t } = usePreferences();
  const locale = language === "zh" ? "zh-CN" : "en-US";
  const semester = useMemo(() => {
    if (!dashboard) return null;
    return (
      dashboard.semesters.find((item) => item.id === dashboard.activeSemesterId) ??
      dashboard.semesters[0] ??
      null
    );
  }, [dashboard]);

  const [courses, setCourses] = useState<Course[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [importOpen, setImportOpen] = useState(false);

  const loadCourses = useCallback(async () => {
    if (!semester?.id) {
      setCourses([]);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      setCourses(await api.listCourses(semester.id));
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setLoading(false);
    }
  }, [semester?.id]);

  useEffect(() => {
    void loadCourses();
  }, [loadCourses]);

  const handleImported = async (summary: ImportSummary) => {
    const main = t("courses.imported", {
      courses: summary.importedCourses,
      sessions: summary.importedSessions,
    });
    const skipped =
      summary.skippedCourses > 0
        ? ` ${t("courses.skipped", { count: summary.skippedCourses })}`
        : "";
    setNotice(`${main}${skipped}`);
    await loadCourses();
    await onRefresh();
  };

  const sectionCount = courses.reduce((count, course) => count + course.sessions.length, 0);

  return (
    <section className="page-section">
      <div className="section-toolbar">
        <div>
          <span className="section-kicker">{t("nav.courses")}</span>
          <h2>{t("courses.title")}</h2>
          {semester && (
            <p className="section-subtitle">
              {semester.name} · {semester.academicYear} · {courses.length}{" "}
              {t("dashboard.courses")} · {t("courses.sessionCount", { count: sectionCount })}
            </p>
          )}
        </div>
        <div className="section-toolbar__actions">
          {semester ? (
            <>
              <button
                className="btn btn--text"
                type="button"
                disabled
                title={t("courses.addCourseSoon")}
              >
                <Icon name="plus" size={17} />
                {t("courses.addCourse")}
              </button>
              <button
                className="btn btn--filled"
                type="button"
                onClick={() => setImportOpen(true)}
              >
                <Icon name="book" size={17} />
                {t("courses.importSis")}
              </button>
            </>
          ) : (
            <button className="btn btn--filled" type="button" onClick={onCreateSemester}>
              <Icon name="plus" size={18} />
              {t("calendar.createSemester")}
            </button>
          )}
        </div>
      </div>

      {notice && (
        <div className="course-notice" role="status">
          <Icon name="check" size={18} />
          <span>{notice}</span>
          <button
            type="button"
            className="icon-button icon-button--small"
            onClick={() => setNotice(null)}
            aria-label={t("common.close")}
          >
            <Icon name="close" size={15} />
          </button>
        </div>
      )}

      {error && (
        <div className="banner banner--error" role="alert">
          <span>{t("courses.loadError")}</span>
          <code>{error}</code>
          <button className="btn btn--text btn--compact" type="button" onClick={() => void loadCourses()}>
            {t("common.retry")}
          </button>
        </div>
      )}

      {loading && courses.length === 0 ? (
        <div className="inline-loading" role="status">
          <span className="spinner" />
          {t("common.loading")}
        </div>
      ) : !semester ? (
        <EmptyState
          icon="graduation"
          title={t("courses.noSemester")}
          description={t("semesters.emptyHint")}
          actionLabel={t("calendar.createSemester")}
          onAction={onCreateSemester}
        />
      ) : courses.length === 0 ? (
        <EmptyState
          icon="book"
          title={t("courses.noCourses")}
          description={t("courses.noCoursesHint")}
          actionLabel={t("courses.importSis")}
          onAction={() => setImportOpen(true)}
        />
      ) : (
        <div className="courses-grid">
          {courses.map((course) => (
            <article
              key={course.id}
              className="course-card"
              style={{ "--course-color": course.color ?? "var(--primary)" } as CSSProperties}
            >
              <span className="course-card__accent" aria-hidden="true" />
              <div className="course-card__head">
                <div>
                  <span className="course-code">{course.code ?? "—"}</span>
                  <h3>{course.name}</h3>
                </div>
                {course.credits != null && (
                  <span className="status-badge">{t("courses.credits", { credits: course.credits })}</span>
                )}
              </div>
              <div className="course-card__meta">
                {course.component && <span>{course.component}</span>}
                {course.section && <span>{course.section}</span>}
                {course.gradingBasis && <span>{course.gradingBasis}</span>}
              </div>
              {course.instructor && (
                <p className="course-card__instructor">
                  <Icon name="graduation" size={15} />
                  {course.instructor}
                </p>
              )}
              <div className="course-sessions">
                {course.sessions.length === 0 ? (
                  <span className="rail-muted">{t("courses.noSessions")}</span>
                ) : (
                  course.sessions.map((session) => (
                    <div key={session.id} className="course-session">
                      <span className="course-session__day">
                        {weekdayName(session.weekday, locale)}
                      </span>
                      <span className="course-session__time">
                        {session.startTime}–{session.endTime}
                      </span>
                      {session.classroom && (
                        <span className="course-session__room">
                          <Icon name="pin" size={13} />
                          {session.classroom}
                        </span>
                      )}
                    </div>
                  ))
                )}
              </div>
              {course.notes && <p className="course-card__notes">{course.notes}</p>}
            </article>
          ))}
        </div>
      )}

      <SisImportDialog
        open={importOpen}
        semesters={dashboard?.semesters ?? []}
        defaultSemesterId={semester?.id}
        onClose={() => setImportOpen(false)}
        onImported={(summary) => void handleImported(summary)}
      />
    </section>
  );
}
