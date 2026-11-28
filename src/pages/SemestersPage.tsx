import { Icon } from "../components/Icon";
import { EmptyState } from "../components/EmptyState";
import { usePreferences } from "../i18n";
import type { Semester } from "../types";

interface SemestersPageProps {
  semesters: Semester[];
  activeSemesterId?: string | null;
  loading: boolean;
  onCreate: () => void;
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

export function SemestersPage({ semesters, activeSemesterId, loading, onCreate }: SemestersPageProps) {
  const { language, t } = usePreferences();
  const locale = language === "zh" ? "zh-CN" : "en-US";
  const activeId = activeSemesterId ?? semesters[0]?.id;

  return (
    <section className="page-section">
      <div className="section-toolbar">
        <div>
          <span className="section-kicker">{t("nav.semesters")}</span>
          <h2>{t("semesters.title")}</h2>
        </div>
        <button className="btn btn--filled" type="button" onClick={onCreate}>
          <Icon name="plus" size={18} />
          {t("semesters.add")}
        </button>
      </div>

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
            const active = semester.id === activeId;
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
              </article>
            );
          })}
        </div>
      )}
    </section>
  );
}
