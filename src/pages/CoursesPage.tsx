import { useCallback, useEffect, useMemo, useState, type CSSProperties } from "react";
import { Icon } from "../components/Icon";
import { EmptyState } from "../components/EmptyState";
import { CourseDialog } from "../components/CourseDialog";
import { CourseExamDialog } from "../components/CourseExamDialog";
import { ScheduleExceptionDialog } from "../components/ScheduleExceptionDialog";
import { SisImportDialog } from "../components/SisImportDialog";
import { formatMonthDayWeekday, formatTime, parseEventDate } from "../calendar/date";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import type { CalendarEvent, Course, DashboardState, ImportSummary } from "../types";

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
      dashboard.semesters.find((item) => !item.isArchived) ??
      dashboard.semesters[0] ??
      null
    );
  }, [dashboard]);

  const [courses, setCourses] = useState<Course[]>([]);
  const [courseExams, setCourseExams] = useState<CalendarEvent[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [importOpen, setImportOpen] = useState(false);
  const [courseDialogOpen, setCourseDialogOpen] = useState(false);
  const [editingCourse, setEditingCourse] = useState<Course | null>(null);
  const [exceptionCourse, setExceptionCourse] = useState<Course | null>(null);
  const [examCourse, setExamCourse] = useState<Course | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);

  const loadCourses = useCallback(async () => {
    if (!semester?.id) {
      setCourses([]);
      setCourseExams([]);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const [loadedCourses, loadedEvents] = await Promise.all([
        api.listCourses(semester.id),
        api.listEvents(semester.id),
      ]);
      setCourses(loadedCourses);
      setCourseExams(loadedEvents.filter((event) => event.eventType === "exam" && Boolean(event.courseId)));
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setLoading(false);
    }
  }, [semester?.id]);

  const examsByCourse = useMemo(() => {
    const map = new Map<string, CalendarEvent[]>();
    for (const exam of courseExams) {
      if (!exam.courseId) continue;
      const list = map.get(exam.courseId) ?? [];
      list.push(exam);
      map.set(exam.courseId, list);
    }
    return map;
  }, [courseExams]);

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

  const openCourseDialog = (course: Course | null = null) => {
    setEditingCourse(course);
    setCourseDialogOpen(true);
  };

  const handleCourseSaved = async () => {
    setNotice(t("courses.courseSaved"));
    await loadCourses();
    await onRefresh();
  };

  const removeCourse = async (course: Course) => {
    if (!window.confirm(t("courses.deleteCourseConfirm"))) return;
    setBusyId(course.id);
    setError(null);
    try {
      await api.deleteCourse(course.id);
      setNotice(t("courses.courseDeleted"));
      await loadCourses();
      await onRefresh();
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusyId(null);
    }
  };

  const sectionCount = courses.reduce((count, course) => count + course.sessions.length, 0);
  const modalOpen = importOpen || courseDialogOpen || Boolean(exceptionCourse) || Boolean(examCourse);

  return (
    <section className={`page-section courses-page${modalOpen ? " is-modal-open" : ""}`}>
      <div className="section-toolbar section-toolbar--compact">
        {semester && (
          <p className="section-context">
            {semester.name} · {semester.academicYear} · {courses.length}{" "}
            {t("dashboard.courses")} · {t("courses.sessionCount", { count: sectionCount })}
          </p>
        )}
        <div className="section-toolbar__actions">
          {semester ? (
            <>
              <button
                className="btn btn--text"
                type="button"
                onClick={() => openCourseDialog()}
              >
                <Icon name="plus" size={17} />
                {t("courses.addCourse")}
              </button>
              <button
                className="btn btn--tonal"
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

      <div className="courses-scroll">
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
              {(examsByCourse.get(course.id)?.length ?? 0) > 0 && (
                <div className="course-exam-pills">
                  {(examsByCourse.get(course.id) ?? []).map((exam) => {
                    const start = parseEventDate(exam.startAt);
                    return (
                      <button
                        key={exam.id}
                        type="button"
                        className="course-exam-pill"
                        onClick={() => setExamCourse(course)}
                      >
                        <Icon name="award" size={12} />
                        <span>{exam.title}</span>
                        <small>
                          {formatMonthDayWeekday(start, locale)} {formatTime(start, locale)}
                        </small>
                      </button>
                    );
                  })}
                </div>
              )}
              {course.notes && <p className="course-card__notes">{course.notes}</p>}
              <div className="course-card__actions">
                <button
                  type="button"
                  className="btn btn--text btn--compact"
                  onClick={() => openCourseDialog(course)}
                  disabled={busyId === course.id}
                >
                  <Icon name="edit" size={15} />
                  {t("courses.editCourse")}
                </button>
                <button
                  type="button"
                  className="btn btn--text btn--compact"
                  onClick={() => setExamCourse(course)}
                  disabled={busyId === course.id}
                  title={t("courses.examsHint")}
                >
                  <Icon name="award" size={15} />
                  {t("courses.exams")}
                  {(examsByCourse.get(course.id)?.length ?? 0) > 0 && (
                    <span>({examsByCourse.get(course.id)!.length})</span>
                  )}
                </button>
                <button
                  type="button"
                  className="btn btn--text btn--compact"
                  onClick={() => setExceptionCourse(course)}
                  disabled={busyId === course.id || course.sessions.length === 0}
                  title={t("courses.exceptionsHint")}
                >
                  <Icon name="calendar" size={15} />
                  {t("courses.exceptions")}
                </button>
                <button
                  type="button"
                  className="btn btn--text btn--compact course-card__delete"
                  onClick={() => void removeCourse(course)}
                  disabled={busyId === course.id}
                >
                  <Icon name="trash" size={15} />
                  {t("courses.deleteCourse")}
                </button>
              </div>
            </article>
          ))}
        </div>
      )}
      </div>

      <SisImportDialog
        open={importOpen}
        semesters={dashboard?.semesters ?? []}
        defaultSemesterId={semester?.id}
        onClose={() => setImportOpen(false)}
        onImported={(summary) => void handleImported(summary)}
      />

      {semester && (
        <CourseDialog
          open={courseDialogOpen}
          semesterId={semester.id}
          course={editingCourse}
          onClose={() => {
            setCourseDialogOpen(false);
            setEditingCourse(null);
          }}
          onSaved={() => void handleCourseSaved()}
        />
      )}
      {semester && exceptionCourse && (
        <ScheduleExceptionDialog
          open={Boolean(exceptionCourse)}
          semesterId={semester.id}
          course={exceptionCourse}
          onClose={() => setExceptionCourse(null)}
          onSaved={() => void onRefresh()}
        />
      )}
      {semester && examCourse && (
        <CourseExamDialog
          open={Boolean(examCourse)}
          semesterId={semester.id}
          course={examCourse}
          exams={examsByCourse.get(examCourse.id) ?? []}
          onClose={() => setExamCourse(null)}
          onChanged={async () => {
            await loadCourses();
            await onRefresh();
          }}
        />
      )}
    </section>
  );
}
