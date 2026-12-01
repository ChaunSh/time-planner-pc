import { useEffect, useState, type FormEvent } from "react";
import { Icon } from "./Icon";
import { M3DateTimePicker } from "./M3DateTimePicker";
import { M3Select } from "./M3Select";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import type { Semester, SemesterDate, SemesterDateKind } from "../types";

interface SemesterDatesDialogProps {
  open: boolean;
  semester: Semester;
  onClose: () => void;
  onSaved: () => void;
}

function toIsoDate(date: Date): string {
  return `${date.getFullYear()}-${`${date.getMonth() + 1}`.padStart(2, "0")}-${`${date.getDate()}`.padStart(2, "0")}`;
}

export function SemesterDatesDialog({ open, semester, onClose, onSaved }: SemesterDatesDialogProps) {
  const { t } = usePreferences();
  const [dates, setDates] = useState<SemesterDate[]>([]);
  const [kind, setKind] = useState<SemesterDateKind>("holiday");
  const [startDate, setStartDate] = useState(() => toIsoDate(new Date()));
  const [endDate, setEndDate] = useState(() => toIsoDate(new Date()));
  const [title, setTitle] = useState("");
  const [notes, setNotes] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const load = async () => {
    try {
      setDates(await api.listSemesterDates(semester.id));
    } catch (cause) {
      setError(errorMessage(cause));
    }
  };

  useEffect(() => {
    if (!open) return;
    const today = toIsoDate(new Date());
    setKind("holiday");
    setStartDate(today);
    setEndDate(today);
    setTitle("");
    setNotes("");
    setError(null);
    setNotice(null);
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, semester.id]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !busy) onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, busy, onClose]);

  if (!open) return null;

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await api.createSemesterDate({
        semesterId: semester.id,
        kind,
        startDate,
        endDate,
        title,
        notes: notes.trim() || null,
      });
      setNotice(t("semesters.dateSaved"));
      setTitle("");
      setNotes("");
      await load();
      onSaved();
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  };

  const remove = async (entry: SemesterDate) => {
    if (!window.confirm(t("semesters.dateDeleteConfirm"))) return;
    setBusy(true);
    setError(null);
    try {
      await api.deleteSemesterDate(entry.id);
      setNotice(t("semesters.dateDeleted"));
      await load();
      onSaved();
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  };

  const kindLabel = (value: SemesterDateKind) =>
    value === "holiday"
      ? t("semesters.kindHoliday")
      : value === "special_teaching"
        ? t("semesters.kindSpecial")
        : value === "exam"
          ? t("semesters.kindExam")
          : t("semesters.kindAcademic");

  return (
    <div
      className="dialog-backdrop"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !busy) onClose();
      }}
    >
      <section className="dialog dialog--wide" role="dialog" aria-modal="true" aria-labelledby="semester-dates-title">
        <header className="dialog__header">
          <div>
            <span className="dialog__icon dialog__icon--tertiary">
              <Icon name="calendar" size={22} />
            </span>
            <h2 id="semester-dates-title">{t("semesters.academicDatesTitle")}</h2>
            <p>{t("semesters.academicDatesHint")}</p>
          </div>
          <button type="button" className="icon-button" onClick={onClose} disabled={busy} aria-label={t("common.close")}>
            <Icon name="close" size={19} />
          </button>
        </header>

        <div className="dialog__form">
          <form className="exception-form" onSubmit={submit}>
            <div className="field-row">
              <label className="field">
                <span>{t("semesters.dateKind")}</span>
                <M3Select
                  value={kind}
                  onChange={(next) => setKind(next as SemesterDateKind)}
                  aria-label={t("semesters.dateKind")}
                  options={[
                    { value: "holiday", label: t("semesters.kindHoliday") },
                    { value: "special_teaching", label: t("semesters.kindSpecial") },
                    { value: "exam", label: t("semesters.kindExam") },
                    { value: "academic", label: t("semesters.kindAcademic") },
                  ]}
                />
              </label>
              <label className="field">
                <span>{t("semesters.dateStart")}</span>
                <M3DateTimePicker mode="date" value={startDate} onChange={setStartDate} required aria-label={t("semesters.dateStart")} />
              </label>
              <label className="field">
                <span>{t("semesters.dateEnd")}</span>
                <M3DateTimePicker mode="date" value={endDate} onChange={setEndDate} required aria-label={t("semesters.dateEnd")} />
              </label>
            </div>
            <label className="field">
              <span>{t("semesters.dateTitle")}</span>
              <input value={title} onChange={(event) => setTitle(event.target.value)} maxLength={120} required />
            </label>
            <label className="field">
              <span>{t("semesters.dateNotes")}</span>
              <input value={notes} onChange={(event) => setNotes(event.target.value)} maxLength={1000} />
            </label>

            {error && (
              <p className="form-error" role="alert">
                {error}
              </p>
            )}
            {notice && <p className="form-success">{notice}</p>}

            <div className="dialog__inline-actions">
              <button className="btn btn--filled" type="submit" disabled={busy || !title.trim()}>
                <Icon name="plus" size={16} />
                {t("semesters.addDate")}
              </button>
            </div>
          </form>

          <div className="exception-list">
            {dates.length === 0 ? (
              <p className="rail-muted">{t("semesters.dateEmpty")}</p>
            ) : (
              dates.map((entry) => (
                <div key={entry.id} className="exception-row">
                  <span className="status-badge">{kindLabel(entry.kind)}</span>
                  <div>
                    <strong>{entry.title}</strong>
                    <p>
                      {entry.startDate}
                      {entry.endDate !== entry.startDate ? ` – ${entry.endDate}` : ""}
                    </p>
                    {entry.notes && <p>{entry.notes}</p>}
                  </div>
                  <button
                    type="button"
                    className="icon-button icon-button--small"
                    onClick={() => void remove(entry)}
                    disabled={busy}
                    aria-label={t("semesters.deleteDate")}
                  >
                    <Icon name="trash" size={15} />
                  </button>
                </div>
              ))
            )}
          </div>
        </div>
      </section>
    </div>
  );
}
