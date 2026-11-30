import { useEffect, useRef, useState, type FormEvent } from "react";
import { Icon } from "./Icon";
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
}

function toIsoDate(date: Date): string {
  const year = date.getFullYear();
  const month = `${date.getMonth() + 1}`.padStart(2, "0");
  const day = `${date.getDate()}`.padStart(2, "0");
  return `${year}-${month}-${day}`;
}

export function SemesterDialog({ open, semester, onClose, onSave, onRefresh }: SemesterDialogProps) {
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

  useEffect(() => {
    if (!open) return;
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
  }, [open, semester]);

  useEffect(() => {
    if (!open) return;
    setError(null);
    const timeout = window.setTimeout(() => inputRef.current?.focus(), 60);
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !busy) onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.clearTimeout(timeout);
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
        className="dialog"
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

        <form className="dialog__form" onSubmit={submit}>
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
              <input
                type="date"
                value={startDate}
                onChange={(event) => setStartDate(event.target.value)}
                required
              />
            </label>
            <label className="field">
              <span>{t("semesters.endDate")}</span>
              <input
                type="date"
                value={endDate}
                onChange={(event) => setEndDate(event.target.value)}
                required
              />
            </label>
          </div>

          <AcademicCalendarImport onRefresh={onRefresh ?? (() => undefined)} />

          {error && (
            <p className="form-error" role="alert">
              {t("errors.saveFailed")} {error}
            </p>
          )}

          <footer className="dialog__actions">
            <button className="btn btn--text" type="button" onClick={onClose} disabled={busy}>
              {t("common.cancel")}
            </button>
            <button className="btn btn--filled" type="submit" disabled={busy}>
              {busy
                ? semester
                  ? t("semesters.saving")
                  : t("semesters.creating")
                : semester
                  ? t("semesters.saveChanges")
                  : t("semesters.create")}
            </button>
          </footer>
        </form>
      </section>
    </div>
  );
}
