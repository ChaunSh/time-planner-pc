import { useEffect, useMemo, useState, type FormEvent } from "react";
import { createPortal } from "react-dom";
import { Icon } from "./Icon";
import { M3Select } from "./M3Select";
import { useDialogLock } from "../hooks/useDialogLock";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import type { ImportSummary, Semester, SisParseResult } from "../types";

interface SisImportDialogProps {
  open: boolean;
  semesters: Semester[];
  defaultSemesterId?: string;
  onClose: () => void;
  onImported: (summary: ImportSummary) => void;
}

export function SisImportDialog({
  open,
  semesters,
  defaultSemesterId,
  onClose,
  onImported,
}: SisImportDialogProps) {
  const { t } = usePreferences();
  useDialogLock(open);
  const [text, setText] = useState("");
  const [result, setResult] = useState<SisParseResult | null>(null);
  const [semesterId, setSemesterId] = useState(defaultSemesterId ?? semesters[0]?.id ?? "");
  const [parsing, setParsing] = useState(false);
  const [importing, setImporting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setError(null);
    if (!semesterId && defaultSemesterId) setSemesterId(defaultSemesterId);
  }, [open, defaultSemesterId, semesterId]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !parsing && !importing) onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, parsing, importing, onClose]);

  const sectionCount = useMemo(
    () => result?.courses.reduce((count, course) => count + course.sections.length, 0) ?? 0,
    [result],
  );

  if (!open) return null;

  const parse = async () => {
    setParsing(true);
    setError(null);
    setResult(null);
    try {
      setResult(await api.parseSisText(text));
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setParsing(false);
    }
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!result || !semesterId) return;
    setImporting(true);
    setError(null);
    try {
      const summary = await api.importSisCourses(semesterId, result.courses);
      onImported(summary);
      onClose();
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setImporting(false);
    }
  };

  return createPortal(
    <div
      className="dialog-backdrop"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !parsing && !importing) onClose();
      }}
    >
      <section
        className="dialog dialog--wide dialog--course"
        role="dialog"
        aria-modal="true"
        aria-labelledby="sis-dialog-title"
      >
        <header className="dialog__header">
          <div>
            <span className="dialog__icon">
              <Icon name="book" size={22} />
            </span>
            <h2 id="sis-dialog-title">{t("courses.importTitle")}</h2>
            <p>{t("courses.importHint")}</p>
          </div>
          <button
            type="button"
            className="icon-button"
            onClick={onClose}
            disabled={parsing || importing}
            aria-label={t("common.close")}
          >
            <Icon name="close" size={19} />
          </button>
        </header>

        <form className="dialog__form" onSubmit={submit}>
          <label className="field">
            <span>{t("courses.importSis")}</span>
            <textarea
              className="sis-textarea"
              value={text}
              onChange={(event) => {
                setText(event.target.value);
                setResult(null);
              }}
              placeholder={t("courses.pastePlaceholder")}
              rows={7}
              spellCheck={false}
            />
          </label>

          <div className="dialog__inline-actions">
            <button
              className="btn btn--tonal"
              type="button"
              onClick={() => void parse()}
              disabled={parsing || text.trim().length === 0}
            >
              <Icon name="sparkles" size={17} />
              {parsing ? t("courses.parsing") : t("courses.parse")}
            </button>
            {result && (
              <span className="parse-summary">
                {t("courses.parsed", { courses: result.courses.length, sections: sectionCount })}
              </span>
            )}
          </div>

          {error && (
            <p className="form-error" role="alert">
              {error}
            </p>
          )}

          {result && (
            <div className="sis-preview">
              <div className="sis-preview__target">
                <label className="field">
                  <span>{t("courses.targetSemester")}</span>
                  <M3Select
                    value={semesterId}
                    onChange={setSemesterId}
                    aria-label={t("courses.targetSemester")}
                    options={[
                      { value: "", label: t("courses.selectSemester") },
                      ...semesters.map((semester) => ({
                        value: semester.id,
                        label: `${semester.name} · ${semester.academicYear}`,
                      })),
                    ]}
                  />
                </label>
              </div>

              <div className="sis-course-preview-list">
                {result.courses.map((course, index) => (
                  <article key={`${course.code}-${index}`} className="sis-course-preview">
                    <div className="sis-course-preview__head">
                      <div>
                        <strong>{course.code}</strong>
                        <h3>{course.name}</h3>
                      </div>
                      {course.units && <span className="status-badge">{course.units} cr</span>}
                    </div>
                    <p className="sis-course-preview__meta">
                      {course.enrollmentStatus}
                      {course.gradingBasis ? ` · ${course.gradingBasis}` : ""}
                    </p>
                    <div className="sis-section-list">
                      {course.sections.length === 0 ? (
                        <span className="rail-muted">{t("courses.noSessions")}</span>
                      ) : (
                        course.sections.map((section, sectionIndex) => (
                          <span
                            key={`${section.classNumber ?? "section"}-${sectionIndex}`}
                            className="sis-section-chip"
                          >
                            {section.section ?? section.component ?? t("courses.sections")}
                            {section.days.length > 0 ? ` · ${section.days.join(" ")}` : ""}
                            {section.startTime ? ` ${section.startTime}–${section.endTime ?? ""}` : ""}
                          </span>
                        ))
                      )}
                    </div>
                    {course.unparsedLines.length > 0 && (
                      <details className="sis-unparsed">
                        <summary>{t("courses.unparsed")}</summary>
                        <pre>{course.unparsedLines.join("\n")}</pre>
                      </details>
                    )}
                  </article>
                ))}
              </div>

              <div className="sis-warning-box">
                <div className="sis-warning-box__head">
                  <Icon name="shield" size={16} />
                  <strong>{t("courses.warnings")}</strong>
                  <span className="count-badge">{result.warnings.length}</span>
                </div>
                {result.warnings.length === 0 ? (
                  <p>{t("courses.noWarnings")}</p>
                ) : (
                  <ul>
                    {result.warnings.map((warning, index) => (
                      <li key={`${warning.kind}-${index}`}>
                        <code>{warning.kind}</code>
                        {warning.message}
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            </div>
          )}

          <footer className="dialog__actions">
            <button
              className="btn btn--text"
              type="button"
              onClick={onClose}
              disabled={parsing || importing}
            >
              {t("common.cancel")}
            </button>
            <button
              className="btn btn--filled"
              type="submit"
              disabled={!result || !semesterId || importing || parsing}
            >
              {importing ? t("courses.importing") : t("courses.import")}
            </button>
          </footer>
        </form>
      </section>
    </div>,
    document.body,
  );
}
