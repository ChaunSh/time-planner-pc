import { useState } from "react";
import { EmptyState } from "../components/EmptyState";
import { Icon } from "../components/Icon";
import { usePreferences } from "../i18n";
import { errorMessage } from "../services/tauri";
import type { Semester } from "../types";

interface SemestersPageProps {
  semesters: Semester[];
  activeSemesterId?: string | null;
  loading: boolean;
  onCreate: () => void;
  onEdit: (semester: Semester) => void;
  onActivate: (semester: Semester) => Promise<void>;
  onArchive: (semester: Semester, archived: boolean) => Promise<void>;
  onDelete: (semester: Semester) => Promise<void>;
  onDates: (semester: Semester) => void;
}

function parseDate(value: string): Date | null {
  const parts = value.split("-").map(Number);
  if (parts.length !== 3 || parts.some(Number.isNaN)) return null;
  return new Date(parts[0], parts[1] - 1, parts[2]);
}

function formatDate(value: string, locale: string): string {
  const date = parseDate(value);
  if (!date) return value;
  return new Intl.DateTimeFormat(locale, {
    year: "numeric",
    month: "short",
    day: "numeric",
  }).format(date);
}

export function SemestersPage({
  semesters,
  activeSemesterId,
  loading,
  onCreate,
  onEdit,
  onActivate,
  onArchive,
  onDelete,
  onDates,
}: SemestersPageProps) {
  const { language, t } = usePreferences();
  const locale = language === "zh" ? "zh-CN" : "en-US";
  const [busyId, setBusyId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const run = async (semester: Semester, action: () => Promise<void>) => {
    setBusyId(semester.id);
    setError(null);
    try {
      await action();
    } catch (cause) {
      setError(`${t("semesters.actionFailed")} ${errorMessage(cause)}`);
    } finally {
      setBusyId(null);
    }
  };

  return (
    <section className="page-section">
      <div className="section-toolbar">
        <div>
          <span className="section-kicker">{t("nav.semesters")}</span>
          <h2>{t("semesters.title")}</h2>
          <p className="section-subtitle">{t("semesters.subtitle")}</p>
        </div>
        <button className="btn btn--filled" type="button" onClick={onCreate}>
          <Icon name="plus" size={18} />
          {t("semesters.add")}
        </button>
      </div>

      {error && (
        <div className="banner banner--error" role="alert">
          <span>{error}</span>
          <button className="btn btn--text btn--compact" type="button" onClick={() => setError(null)}>
            {t("common.close")}
          </button>
        </div>
      )}

      {loading && semesters.length === 0 ? (
        <div className="inline-loading" role="status">
          <span className="spinner" />
          {t("common.loading")}
        </div>
      ) : semesters.length === 0 ? (
        <EmptyState
          icon="graduation"
          title={t("semesters.emptyTitle")}
          description={t("semesters.emptyHint")}
          actionLabel={t("semesters.add")}
          onAction={onCreate}
        />
      ) : (
        <div className="semester-grid">
          {semesters.map((semester) => {
            const active = semester.id === activeSemesterId;
            const busy = busyId === semester.id;
            return (
              <article key={semester.id} className={`semester-card${active ? " is-active" : ""}`}>
                <div className="semester-card__top">
                  <span className="semester-card__mark">
                    <Icon name="graduation" size={22} />
                  </span>
                  <div className="semester-card__badges">
                    {active && <span className="status-badge status-badge--primary">{t("semesters.active")}</span>}
                    {semester.isArchived && <span className="status-badge">{t("semesters.archived")}</span>}
                  </div>
                </div>
                <h3>{semester.name}</h3>
                <p className="semester-card__year">{semester.academicYear}</p>
                <div className="semester-card__dates">
                  <span>{formatDate(semester.startDate, locale)}</span>
                  <Icon name="arrow-right" size={15} />
                  <span>{formatDate(semester.endDate, locale)}</span>
                </div>
                <div className="semester-card__foot">
                  <span>{t("semesters.created")}</span>
                  <span>{formatDate(semester.createdAt.slice(0, 10), locale)}</span>
                </div>
                <div className="semester-card__actions">
                  {!active && !semester.isArchived && (
                    <button
                      type="button"
                      className="btn btn--tonal btn--compact"
                      disabled={busy}
                      onClick={() => void run(semester, () => onActivate(semester))}
                    >
                      <Icon name="check" size={15} />
                      {t("semesters.setActive")}
                    </button>
                  )}
                  <button
                    type="button"
                    className="btn btn--text btn--compact"
                    disabled={busy}
                    onClick={() => onEdit(semester)}
                  >
                    <Icon name="edit" size={15} />
                    {t("semesters.edit")}
                  </button>
                  <button
                    type="button"
                    className="btn btn--text btn--compact"
                    disabled={busy}
                    onClick={() => onDates(semester)}
                  >
                    <Icon name="calendar" size={15} />
                    {t("semesters.academicDates")}
                  </button>
                  <button
                    type="button"
                    className="btn btn--text btn--compact"
                    disabled={busy}
                    onClick={() =>
                      void run(semester, () => onArchive(semester, !semester.isArchived))
                    }
                  >
                    <Icon name="archive" size={15} />
                    {semester.isArchived ? t("semesters.unarchive") : t("semesters.archive")}
                  </button>
                  <button
                    type="button"
                    className="btn btn--text btn--compact semester-card__delete"
                    disabled={busy}
                    onClick={() => {
                      if (window.confirm(t("semesters.deleteConfirm"))) {
                        void run(semester, () => onDelete(semester));
                      }
                    }}
                  >
                    <Icon name="trash" size={15} />
                    {t("semesters.delete")}
                  </button>
                </div>
              </article>
            );
          })}
        </div>
      )}
    </section>
  );
}
