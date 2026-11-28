import { Icon } from "../components/Icon";
import { EmptyState } from "../components/EmptyState";
import { usePreferences } from "../i18n";

export function CoursesPage() {
  const { t } = usePreferences();
  return (
    <section className="page-section">
      <div className="section-toolbar">
        <div>
          <span className="section-kicker">{t("nav.courses")}</span>
          <h2>{t("courses.title")}</h2>
        </div>
        <span className="status-badge status-badge--primary">{t("common.comingSoon")}</span>
      </div>

      <EmptyState
        icon="book"
        title={t("courses.emptyTitle")}
        description={t("courses.emptyHint")}
      />

      <div className="feature-strip">
        <article>
          <span className="feature-strip__icon">
            <Icon name="calendar" size={19} />
          </span>
          <h3>{t("dashboard.sessions")}</h3>
          <p>{t("calendar.noClassesHint")}</p>
        </article>
        <article>
          <span className="feature-strip__icon">
            <Icon name="database" size={19} />
          </span>
          <h3>{t("settings.database")}</h3>
          <p>{t("dashboard.setupHint")}</p>
        </article>
        <article>
          <span className="feature-strip__icon">
            <Icon name="shield" size={19} />
          </span>
          <h3>{t("settings.privacy")}</h3>
          <p>{t("settings.privacyBody")}</p>
        </article>
      </div>
    </section>
  );
}
