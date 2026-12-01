import { useEffect, useRef, useState, type FormEvent } from "react";
import { toIsoDate } from "../calendar/date";
import { useDialogLock } from "../hooks/useDialogLock";
import { Icon } from "./Icon";
import { M3DateTimePicker } from "./M3DateTimePicker";
import { AcademicCalendarImport } from "@platform";
import { usePreferences } from "../i18n";
import { errorMessage } from "../services/tauri";
import type { CreateSemesterInput, Semester } from "../types";

interface SemesterDialogProps {
  open: boolean;
  semester?: Semester | null;
  onClose: () => void;
  onSave: (input: CreateSemesterInput) => Promise<unknown>;
  onRefresh?: () => Promise<void> | void;
  onEnsureSemester?: (input: CreateSemesterInput) => Promise<Semester>;
}

export function SemesterDialog({ open, semester, onClose, onSave, onRefresh, onEnsureSemester }: SemesterDialogProps) {
  useDialogLock(open);
  const { t } = usePreferences();
  const inputRef = useRef<HTMLInputElement>(null);
  const [name, setName] = useState("");
  const [academicYear, setAcademicYear] = useState("2026–27");
  const [startDate, setStartDate] = useState(() => toIsoDate(new Date()));
  const [endDate, setEndDate] = useState(() => {
    const date = new Date();
    date.setMonth(date.getMonth() + 4);
    return toIsoDate(date);
  });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [pdfExpanded, setPdfExpanded] = useState(false);

  useEffect(() => {
    if (!open) return;
    setPdfExpanded(false);
    if (semester) {
      setName(semester.name);
      setAcademicYear(semester.academicYear);
      setStartDate(semester.startDate);
      setEndDate(semester.endDate);
    } else {
      setName("");
      setAcademicYear("2026–27");
      setStartDate(toIsoDate(new Date()));
      const date = new Date();
      date.setMonth(date.getMonth() + 4);
      setEndDate(toIsoDate(date));
    }
  // Initialize once when the dialog opens. Saving the current draft for PDF
  // import changes the semester prop but must not reset the form or collapse
  // the results column.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  useEffect(() => {
    if (!open) return;
    setError(null);
    const timeout = window.setTimeout(() => inputRef.current?.focus(), 60);
    return () => window.clearTimeout(timeout);
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !busy) onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [open, busy, onClose]);

  if (!open) return null;

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await onSave({ name, academicYear, startDate, endDate });
      setName("");
      onClose();
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div
      className="dialog-backdrop"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !busy) onClose();
      }}
    >
      <section
        className={`dialog dialog--semester${pdfExpanded ? " is-pdf-expanded" : ""}`}
        role="dialog"
        aria-modal="true"
        aria-labelledby="semester-dialog-title"
      >
        <header className="dialog__header">
          <div>
            <span className="dialog__icon">
              <Icon name="graduation" size={22} />
            </span>
            <h2 id="semester-dialog-title">
              {semester ? t("semesters.editDialogTitle") : t("semesters.dialogTitle")}
            </h2>
            <p>{semester ? t("semesters.editDialogHint") : t("semesters.dialogHint")}</p>
          </div>
          <button
            type="button"
            className="icon-button"
            onClick={onClose}
            disabled={busy}
            aria-label={t("common.close")}
          >
            <Icon name="close" size={19} />
          </button>
        </header>

        <div className="dialog__form semester-dialog__form">
          <div className="semester-dialog__body">
          <div className="semester-dialog__main">
          <form id="semester-form" className="semester-dialog__fields" onSubmit={submit}>
          <label className="field">
            <span>{t("semesters.name")}</span>
            <input
              ref={inputRef}
              value={name}
              onChange={(event) => setName(event.target.value)}
              placeholder={t("semesters.namePlaceholder")}
              maxLength={120}
              required
            />
          </label>
          <label className="field">
            <span>{t("semesters.academicYear")}</span>
            <input
              value={academicYear}
              onChange={(event) => setAcademicYear(event.target.value)}
              placeholder={t("semesters.yearPlaceholder")}
              maxLength={20}
              required
            />
          </label>
          <div className="field-row">
            <label className="field">
              <span>{t("semesters.startDate")}</span>
              <M3DateTimePicker
                mode="date"
                value={startDate}
                onChange={setStartDate}
                required
                aria-label={t("semesters.startDate")}
              />
            </label>
            <label className="field">
              <span>{t("semesters.endDate")}</span>
              <M3DateTimePicker
                mode="date"
                value={endDate}
                onChange={setEndDate}
                required
                aria-label={t("semesters.endDate")}
              />
            </label>
          </div>
          </form>

          <AcademicCalendarImport
            onRefresh={onRefresh ?? (() => undefined)}
            expanded={pdfExpanded}
            onExpandedChange={setPdfExpanded}
            draftSemesterName={name}
            onEnsureSemester={
              onEnsureSemester
                ? () => onEnsureSemester({ name, academicYear, startDate, endDate })
                : undefined
            }
          />

          {error && (
            <p className="form-error" role="alert">
              {t("errors.saveFailed")} {error}
            </p>
          )}
          </div>
          {pdfExpanded && <aside className="semester-dialog__results" id="academic-pdf-results" />}
          </div>
        </div>
        <footer className="dialog__actions semester-dialog__actions">
          <button className="btn btn--text" type="button" onClick={onClose} disabled={busy}>
            {t("common.cancel")}
          </button>
          <button className="btn btn--filled" type="submit" form="semester-form" disabled={busy}>
            {busy
              ? semester
                ? t("semesters.saving")
                : t("semesters.creating")
              : semester
                ? t("semesters.saveChanges")
                : t("semesters.create")}
          </button>
        </footer>
      </section>
    </div>
  );
}
