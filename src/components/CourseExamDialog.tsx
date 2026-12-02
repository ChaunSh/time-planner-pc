import { useEffect, useState, type FormEvent } from "react";
import { createPortal } from "react-dom";
import { Icon } from "./Icon";
import { M3DateTimePicker } from "./M3DateTimePicker";
import { formatMonthDayWeekday, formatTime, parseEventDate } from "../calendar/date";
import { useDialogLock } from "../hooks/useDialogLock";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import type { CalendarEvent, Course } from "../types";

interface CourseExamDialogProps {
  open: boolean;
  semesterId: string;
  course: Course;
  exams: CalendarEvent[];
  onClose: () => void;
  onChanged: () => Promise<void> | void;
}

function toDateTimeInput(date: Date): string {
  const year = date.getFullYear();
  const month = `${date.getMonth() + 1}`.padStart(2, "0");
  const day = `${date.getDate()}`.padStart(2, "0");
  const hour = `${date.getHours()}`.padStart(2, "0");
  const minute = `${date.getMinutes()}`.padStart(2, "0");
  return `${year}-${month}-${day}T${hour}:${minute}`;
}

function localOffset(date: Date): string {
  const offset = -date.getTimezoneOffset();
  const sign = offset >= 0 ? "+" : "-";
  const absolute = Math.abs(offset);
  return `${sign}${`${Math.floor(absolute / 60)}`.padStart(2, "0")}:${`${absolute % 60}`.padStart(2, "0")}`;
}

function toRfc3339(input: string): string {
  const date = new Date(input);
  if (Number.isNaN(date.getTime())) throw new Error("Invalid date");
  const datePart = `${date.getFullYear()}-${`${date.getMonth() + 1}`.padStart(2, "0")}-${`${date.getDate()}`.padStart(2, "0")}`;
  const timePart = `${`${date.getHours()}`.padStart(2, "0")}:${`${date.getMinutes()}`.padStart(2, "0")}:00`;
  return `${datePart}T${timePart}${localOffset(date)}`;
}

export function CourseExamDialog({
  open,
  semesterId,
  course,
  exams,
  onClose,
  onChanged,
}: CourseExamDialogProps) {
  const { language, t } = usePreferences();
  const locale = language === "zh" ? "zh-CN" : "en-US";
  useDialogLock(open);

  const courseLabel = course.code ? `${course.code} ${course.name}` : course.name;
  const [editing, setEditing] = useState<CalendarEvent | null>(null);
  const [title, setTitle] = useState("");
  const [start, setStart] = useState("");
  const [end, setEnd] = useState("");
  const [location, setLocation] = useState("");
  const [notes, setNotes] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const resetForm = () => {
    const base = new Date();
    base.setDate(base.getDate() + 7);
    base.setHours(9, 0, 0, 0);
    const finish = new Date(base);
    finish.setHours(11, 0, 0, 0);
    setEditing(null);
    setTitle(`${course.code ?? course.name} `);
    setStart(toDateTimeInput(base));
    setEnd(toDateTimeInput(finish));
    setLocation("");
    setNotes("");
  };

  useEffect(() => {
    if (!open) return;
    setError(null);
    setNotice(null);
    resetForm();
  }, [open, course.id]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !busy) onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, busy, onClose]);

  if (!open) return null;

  const startEditing = (exam: CalendarEvent) => {
    setEditing(exam);
    setTitle(exam.title);
    setStart(toDateTimeInput(new Date(exam.startAt)));
    setEnd(toDateTimeInput(new Date(exam.endAt)));
    setLocation(exam.location ?? "");
    setNotes(exam.description ?? "");
    setError(null);
  };

  const submit = async (submitEvent: FormEvent) => {
    submitEvent.preventDefault();
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const payload = {
        semesterId,
        title,
        description: notes || null,
        location: location || null,
        startAt: toRfc3339(start),
        endAt: toRfc3339(end),
        allDay: false,
        eventType: "exam",
        repeatPattern: null,
        repeatUntil: null,
        courseId: course.id,
      };
      if (editing) {
        await api.updateEvent({ ...payload, id: editing.id });
      } else {
        await api.createEvent(payload);
      }
      setNotice(t("courses.examSaved"));
      resetForm();
      await onChanged();
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  };

  const remove = async (exam: CalendarEvent) => {
    if (!window.confirm(t("courses.examDeleteConfirm"))) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await api.deleteEvent(exam.id);
      if (editing?.id === exam.id) resetForm();
      setNotice(t("courses.examDeleted"));
      await onChanged();
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  };

  return createPortal(
    <div
      className="dialog-backdrop"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !busy) onClose();
      }}
    >
      <section
        className="dialog dialog--calendar"
        role="dialog"
        aria-modal="true"
        aria-labelledby="course-exam-dialog-title"
      >
        <header className="dialog__header">
          <div>
            <span className="dialog__icon dialog__icon--tertiary">
              <Icon name="award" size={22} />
            </span>
            <h2 id="course-exam-dialog-title">
              {t("courses.examsTitle")} · {courseLabel}
            </h2>
            <p>{t("courses.examsHint")}</p>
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

        <div className="dialog__form">
          {exams.length === 0 ? (
            <p className="rail-muted">{t("courses.examEmpty")}</p>
          ) : (
            <div className="course-exam-list">
              {exams.map((exam) => {
                const s = parseEventDate(exam.startAt);
                const e = parseEventDate(exam.endAt);
                return (
                  <div key={exam.id} className="course-exam-row">
                    <span className="event-dot event-dot--exam" />
                    <div className="course-exam-row__copy">
                      <strong>{exam.title}</strong>
                      <p>
                        {formatMonthDayWeekday(s, locale)} · {formatTime(s, locale)}–{formatTime(e, locale)}
                        {exam.location ? ` · ${exam.location}` : ""}
                      </p>
                      {exam.description && <small>{exam.description}</small>}
                    </div>
                    <button
                      type="button"
                      className="icon-button icon-button--small"
                      disabled={busy}
                      onClick={() => startEditing(exam)}
                      aria-label={t("courses.editExam")}
                    >
                      <Icon name="edit" size={14} />
                    </button>
                    <button
                      type="button"
                      className="icon-button icon-button--small"
                      disabled={busy}
                      onClick={() => void remove(exam)}
                      aria-label={t("courses.deleteCourse")}
                    >
                      <Icon name="trash" size={14} />
                    </button>
                  </div>
                );
              })}
            </div>
          )}

          <form className="course-exam-form" onSubmit={submit}>
            <h3 className="settings-subheading">
              {editing ? t("courses.editExam") : t("courses.addExam")}
            </h3>
            <label className="field">
              <span>{t("courses.examTitle")}</span>
              <input
                value={title}
                onChange={(event) => setTitle(event.target.value)}
                placeholder={t("courses.examTitlePlaceholder")}
                required
                maxLength={200}
              />
            </label>

            <div className="field-row">
              <label className="field">
                <span>{t("calendar.start")}</span>
                <M3DateTimePicker
                  mode="datetime-local"
                  value={start}
                  onChange={setStart}
                  required
                  aria-label={t("calendar.start")}
                />
              </label>
              <label className="field">
                <span>{t("calendar.end")}</span>
                <M3DateTimePicker
                  mode="datetime-local"
                  value={end}
                  onChange={setEnd}
                  required
                  aria-label={t("calendar.end")}
                />
              </label>
            </div>

            <label className="field">
              <span>{t("courses.examLocation")}</span>
              <input
                value={location}
                onChange={(event) => setLocation(event.target.value)}
                maxLength={200}
              />
            </label>

            <label className="field">
              <span>{t("courses.examNotes")}</span>
              <textarea
                className="field-textarea"
                value={notes}
                onChange={(event) => setNotes(event.target.value)}
                rows={2}
                maxLength={2000}
              />
            </label>

            {notice && <p className="form-success">{notice}</p>}
            {error && (
              <p className="form-error" role="alert">
                {error}
              </p>
            )}

            <footer className="dialog__actions">
              {editing && (
                <button
                  className="btn btn--text"
                  type="button"
                  onClick={resetForm}
                  disabled={busy}
                >
                  {t("common.cancel")}
                </button>
              )}
              <button
                className="btn btn--filled"
                type="submit"
                disabled={busy || !title.trim()}
              >
                <Icon name={editing ? "check" : "plus"} size={15} />
                {editing ? t("common.save") : t("courses.addExam")}
              </button>
            </footer>
          </form>
        </div>
      </section>
    </div>,
    document.body,
  );
}
