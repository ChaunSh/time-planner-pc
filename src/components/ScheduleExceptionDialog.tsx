import { useEffect, useState, type FormEvent } from "react";
import { Icon } from "./Icon";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import type { Course, ScheduleException, ScheduleExceptionType } from "../types";

interface ScheduleExceptionDialogProps {
  open: boolean;
  semesterId: string;
  course: Course;
  onClose: () => void;
  onSaved: () => void;
}

function toIsoDate(date: Date): string {
  return `${date.getFullYear()}-${`${date.getMonth() + 1}`.padStart(2, "0")}-${`${date.getDate()}`.padStart(2, "0")}`;
}

function weekdayLabel(weekday: number, locale: string): string {
  return new Intl.DateTimeFormat(locale, { weekday: "short" }).format(
    new Date(2026, 8, 6 + weekday),
  );
}

function nextOccurrence(weekday: number): string {
  const date = new Date();
  while ((date.getDay() === 0 ? 7 : date.getDay()) !== weekday) {
    date.setDate(date.getDate() + 1);
  }
  return toIsoDate(date);
}

export function ScheduleExceptionDialog({
  open,
  semesterId,
  course,
  onClose,
  onSaved,
}: ScheduleExceptionDialogProps) {
  const { language, t } = usePreferences();
  const locale = language === "zh" ? "zh-CN" : "en-US";
  const [exceptions, setExceptions] = useState<ScheduleException[]>([]);
  const [sessionId, setSessionId] = useState(course.sessions[0]?.id ?? "");
  const [originalDate, setOriginalDate] = useState(() =>
    nextOccurrence(course.sessions[0]?.weekday ?? 1),
  );
  const [exceptionType, setExceptionType] = useState<ScheduleExceptionType>("cancelled");
  const [newDate, setNewDate] = useState(() =>
    nextOccurrence(course.sessions[0]?.weekday ?? 1),
  );
  const [newStart, setNewStart] = useState(course.sessions[0]?.startTime ?? "09:00");
  const [newEnd, setNewEnd] = useState(course.sessions[0]?.endTime ?? "10:30");
  const [newClassroom, setNewClassroom] = useState("");
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const load = async () => {
    try {
      const all = await api.listScheduleExceptions(semesterId);
      setExceptions(all.filter((exception) => exception.courseId === course.id));
    } catch (cause) {
      setError(errorMessage(cause));
    }
  };

  useEffect(() => {
    if (!open) return;
    setSessionId(course.sessions[0]?.id ?? "");
    const firstDate = nextOccurrence(course.sessions[0]?.weekday ?? 1);
    setOriginalDate(firstDate);
    setExceptionType("cancelled");
    setNewDate(firstDate);
    setNewStart(course.sessions[0]?.startTime ?? "09:00");
    setNewEnd(course.sessions[0]?.endTime ?? "10:30");
    setNewClassroom("");
    setNote("");
    setError(null);
    setNotice(null);
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, course.id, semesterId]);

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
    if (!sessionId) return;
    setBusy(true);
    setError(null);
    try {
      await api.createScheduleException({
        classSessionId: sessionId,
        originalDate,
        exceptionType,
        newDate: exceptionType === "cancelled" ? null : newDate,
        newStartTime: exceptionType === "cancelled" ? null : newStart,
        newEndTime: exceptionType === "cancelled" ? null : newEnd,
        newClassroom: exceptionType === "cancelled" ? null : newClassroom.trim() || null,
        note: note.trim() || null,
      });
      setNotice(t("courses.exceptionSaved"));
      await load();
      onSaved();
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  };

  const remove = async (exception: ScheduleException) => {
    if (!window.confirm(t("courses.exceptionDeleteConfirm"))) return;
    setBusy(true);
    setError(null);
    try {
      await api.deleteScheduleException(exception.id);
      setNotice(t("courses.exceptionDeleted"));
      await load();
      onSaved();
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
      <section className="dialog dialog--wide" role="dialog" aria-modal="true" aria-labelledby="exceptions-title">
        <header className="dialog__header">
          <div>
            <span className="dialog__icon dialog__icon--tertiary">
              <Icon name="calendar" size={22} />
            </span>
            <h2 id="exceptions-title">{t("courses.exceptionsTitle")}</h2>
            <p>{t("courses.exceptionsHint")}</p>
          </div>
          <button type="button" className="icon-button" onClick={onClose} disabled={busy} aria-label={t("common.close")}>
            <Icon name="close" size={19} />
          </button>
        </header>

        <div className="dialog__form">
          {course.sessions.length === 0 ? (
            <p className="form-error">{t("courses.noSessionsForException")}</p>
          ) : (
            <form className="exception-form" onSubmit={submit}>
              <div className="field-row">
                <label className="field">
                  <span>{t("courses.exceptionSession")}</span>
                  <select
                    value={sessionId}
                    onChange={(event) => {
                      const nextId = event.target.value;
                      const session = course.sessions.find((item) => item.id === nextId);
                      setSessionId(nextId);
                      if (session) {
                        const nextDate = nextOccurrence(session.weekday);
                        setOriginalDate(nextDate);
                        setNewDate(nextDate);
                        setNewStart(session.startTime);
                        setNewEnd(session.endTime);
                      }
                    }}
                  >
                    {course.sessions.map((session) => (
                      <option key={session.id} value={session.id}>
                        {weekdayLabel(session.weekday, locale)} · {session.startTime}–{session.endTime}
                      </option>
                    ))}
                  </select>
                </label>
                <label className="field">
                  <span>{t("courses.originalDate")}</span>
                  <input
                    type="date"
                    value={originalDate}
                    onChange={(event) => setOriginalDate(event.target.value)}
                    required
                  />
                </label>
                <label className="field">
                  <span>{t("courses.exceptionType")}</span>
                  <select
                    value={exceptionType}
                    onChange={(event) => setExceptionType(event.target.value as ScheduleExceptionType)}
                  >
                    <option value="cancelled">{t("courses.typeCancelled")}</option>
                    <option value="moved">{t("courses.typeMoved")}</option>
                    <option value="makeup">{t("courses.typeMakeup")}</option>
                  </select>
                </label>
              </div>

              {exceptionType !== "cancelled" && (
                <div className="field-row">
                  <label className="field">
                    <span>{t("courses.newDate")}</span>
                    <input type="date" value={newDate} onChange={(event) => setNewDate(event.target.value)} required />
                  </label>
                  <label className="field">
                    <span>{t("courses.newStart")}</span>
                    <input type="time" value={newStart} onChange={(event) => setNewStart(event.target.value)} required />
                  </label>
                  <label className="field">
                    <span>{t("courses.newEnd")}</span>
                    <input type="time" value={newEnd} onChange={(event) => setNewEnd(event.target.value)} required />
                  </label>
                  <label className="field">
                    <span>{t("courses.newClassroom")}</span>
                    <input value={newClassroom} onChange={(event) => setNewClassroom(event.target.value)} maxLength={120} />
                  </label>
                </div>
              )}

              <label className="field">
                <span>{t("courses.exceptionNote")}</span>
                <input value={note} onChange={(event) => setNote(event.target.value)} maxLength={1000} />
              </label>

              {error && (
                <p className="form-error" role="alert">
                  {error}
                </p>
              )}
              {notice && <p className="form-success">{notice}</p>}

              <div className="dialog__inline-actions">
                <button className="btn btn--filled" type="submit" disabled={busy || !sessionId}>
                  <Icon name="plus" size={16} />
                  {t("courses.addException")}
                </button>
              </div>
            </form>
          )}

          <div className="exception-list">
            {exceptions.length === 0 ? (
              <p className="rail-muted">{t("courses.exceptionEmpty")}</p>
            ) : (
              exceptions.map((exception) => (
                <div key={exception.id} className="exception-row">
                  <span className={`status-badge${exception.exceptionType === "cancelled" ? " status-badge--error" : ""}`}>
                    {exception.exceptionType === "cancelled"
                      ? t("courses.typeCancelled")
                      : exception.exceptionType === "moved"
                        ? t("courses.typeMoved")
                        : t("courses.typeMakeup")}
                  </span>
                  <div>
                    <strong>{exception.originalDate}</strong>
                    {exception.newDate && (
                      <p>
                        {exception.newDate} · {exception.newStartTime}–{exception.newEndTime}
                        {exception.newClassroom ? ` · ${exception.newClassroom}` : ""}
                      </p>
                    )}
                    {exception.note && <p>{exception.note}</p>}
                  </div>
                  <button
                    type="button"
                    className="icon-button icon-button--small"
                    onClick={() => void remove(exception)}
                    disabled={busy}
                    aria-label={t("courses.deleteException")}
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
