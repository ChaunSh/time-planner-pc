import { useEffect, useRef, useState, type FormEvent } from "react";
import { createPortal } from "react-dom";
import { Icon } from "./Icon";
import { M3ColorPicker } from "./M3ColorPicker";
import { M3DateTimePicker } from "./M3DateTimePicker";
import { M3NumberInput } from "./M3NumberInput";
import { M3Select } from "./M3Select";
import { useDialogLock } from "../hooks/useDialogLock";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import type { Course, CourseSessionInput, CourseWriteInput } from "../types";

interface CourseDialogProps {
  open: boolean;
  semesterId: string;
  course?: Course | null;
  onClose: () => void;
  onSaved: (course: Course) => void;
}

interface SessionDraft extends CourseSessionInput {
  key: string;
}

function newSession(): SessionDraft {
  return {
    key: crypto.randomUUID(),
    weekday: 1,
    startTime: "09:00",
    endTime: "10:30",
    classroom: "",
    firstDate: "",
    lastDate: "",
    teachingWeeks: "all",
  };
}

function weekMode(value: string | null | undefined): "all" | "odd" | "even" | "custom" {
  if (!value) return "all";
  if (value === "all" || value === "odd" || value === "even") return value;
  return "custom";
}

export function CourseDialog({ open, semesterId, course, onClose, onSaved }: CourseDialogProps) {
  const { t } = usePreferences();
  useDialogLock(open);
  const inputRef = useRef<HTMLInputElement>(null);
  const [code, setCode] = useState("");
  const [name, setName] = useState("");
  const [section, setSection] = useState("");
  const [component, setComponent] = useState("");
  const [credits, setCredits] = useState("");
  const [gradingBasis, setGradingBasis] = useState("");
  const [instructor, setInstructor] = useState("");
  const [color, setColor] = useState("#4F46E5");
  const [notes, setNotes] = useState("");
  const [sessions, setSessions] = useState<SessionDraft[]>([newSession()]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    if (course) {
      setCode(course.code ?? "");
      setName(course.name);
      setSection(course.section ?? "");
      setComponent(course.component ?? "");
      setCredits(course.credits == null ? "" : String(course.credits));
      setGradingBasis(course.gradingBasis ?? "");
      setInstructor(course.instructor ?? "");
      setColor(course.color ?? "#4F46E5");
      setNotes(course.notes ?? "");
      setSessions(
        course.sessions.length === 0
          ? [newSession()]
          : course.sessions.map((session) => ({
              key: session.id,
              id: session.id,
              weekday: session.weekday,
              startTime: session.startTime,
              endTime: session.endTime,
              classroom: session.classroom ?? "",
              firstDate: session.firstDate ?? "",
              lastDate: session.lastDate ?? "",
              teachingWeeks: session.teachingWeeks ?? "all",
            })),
      );
    } else {
      setCode("");
      setName("");
      setSection("");
      setComponent("");
      setCredits("");
      setGradingBasis("");
      setInstructor("");
      setColor("#4F46E5");
      setNotes("");
      setSessions([newSession()]);
    }
    setError(null);
    const timeout = window.setTimeout(() => inputRef.current?.focus(), 60);
    return () => window.clearTimeout(timeout);
  }, [open, course]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !busy) onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, busy, onClose]);

  if (!open) return null;

  const updateSession = (key: string, patch: Partial<CourseSessionInput>) => {
    setSessions((current) =>
      current.map((session) => (session.key === key ? { ...session, ...patch } : session)),
    );
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    setBusy(true);
    setError(null);
    const payload: CourseWriteInput = {
      code: code.trim() || null,
      name: name.trim(),
      section: section.trim() || null,
      component: component.trim() || null,
      credits: credits.trim() ? Number(credits) : null,
      gradingBasis: gradingBasis.trim() || null,
      instructor: instructor.trim() || null,
      color,
      notes: notes.trim() || null,
      sessions: sessions.map(({ key: _key, ...session }) => ({
        ...session,
        classroom: session.classroom?.trim() || null,
        firstDate: session.firstDate || null,
        lastDate: session.lastDate || null,
      })),
    };
    try {
      const saved = course
        ? await api.updateCourse({ ...payload, id: course.id })
        : await api.createCourse({ ...payload, semesterId });
      onSaved(saved);
      onClose();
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
      <section className="dialog dialog--wide dialog--course" role="dialog" aria-modal="true" aria-labelledby="course-dialog-title">
        <header className="dialog__header">
          <div>
            <span className="dialog__icon dialog__icon--secondary">
              <Icon name="book" size={22} />
            </span>
            <h2 id="course-dialog-title">
              {course ? t("courses.editTitle") : t("courses.addTitle")}
            </h2>
            <p>{course ? t("courses.editHint") : t("courses.addHint")}</p>
          </div>
          <button type="button" className="icon-button" onClick={onClose} disabled={busy} aria-label={t("common.close")}>
            <Icon name="close" size={19} />
          </button>
        </header>

        <form className="dialog__form" onSubmit={submit}>
          <div className="field-row">
            <label className="field">
              <span>{t("courses.fieldCode")}</span>
              <input value={code} onChange={(event) => setCode(event.target.value)} maxLength={30} />
            </label>
            <label className="field">
              <span>{t("courses.fieldName")}</span>
              <input
                ref={inputRef}
                value={name}
                onChange={(event) => setName(event.target.value)}
                maxLength={200}
                required
              />
            </label>
          </div>
          <div className="field-row">
            <label className="field">
              <span>{t("courses.fieldSection")}</span>
              <input value={section} onChange={(event) => setSection(event.target.value)} maxLength={40} />
            </label>
            <label className="field">
              <span>{t("courses.fieldComponent")}</span>
              <input value={component} onChange={(event) => setComponent(event.target.value)} maxLength={40} />
            </label>
            <label className="field">
              <span>{t("courses.fieldCredits")}</span>
              <M3NumberInput
                min={0}
                max={30}
                step={0.5}
                value={credits}
                onValueChange={setCredits}
              />
            </label>
          </div>
          <div className="field-row">
            <label className="field">
              <span>{t("courses.fieldInstructor")}</span>
              <input value={instructor} onChange={(event) => setInstructor(event.target.value)} maxLength={200} />
            </label>
            <label className="field">
              <span>{t("courses.fieldGradingBasis")}</span>
              <input value={gradingBasis} onChange={(event) => setGradingBasis(event.target.value)} maxLength={80} />
            </label>
            <label className="field field--color">
              <span>{t("courses.fieldColor")}</span>
              <M3ColorPicker
                value={color}
                onChange={setColor}
                aria-label={t("courses.fieldColor")}
              />
            </label>
          </div>
          <label className="field">
            <span>{t("courses.fieldNotes")}</span>
            <textarea value={notes} onChange={(event) => setNotes(event.target.value)} rows={2} />
          </label>

          <div className="course-session-editor">
            <div className="course-session-editor__head">
              <h3>{t("courses.sessions")}</h3>
              <button
                type="button"
                className="btn btn--tonal btn--compact"
                onClick={() => setSessions((current) => [...current, newSession()])}
              >
                <Icon name="plus" size={15} />
                {t("courses.addSession")}
              </button>
            </div>
            {sessions.map((session) => (
              <div key={session.key} className="course-session-editor__row">
                <label className="field field--narrow">
                  <span>{t("courses.weekday")}</span>
                  <M3Select
                    value={String(session.weekday)}
                    onChange={(next) => updateSession(session.key, { weekday: Number(next) })}
                    aria-label={t("courses.weekday")}
                    options={[1, 2, 3, 4, 5, 6, 7].map((weekday) => ({
                      value: String(weekday),
                      label: new Intl.DateTimeFormat(undefined, { weekday: "short" }).format(
                        new Date(2026, 8, 6 + weekday),
                      ),
                    }))}
                  />
                </label>
                <label className="field field--narrow">
                  <span>{t("courses.startTime")}</span>
                  <M3DateTimePicker
                    mode="time"
                    value={session.startTime}
                    onChange={(next) => updateSession(session.key, { startTime: next })}
                    required
                    aria-label={t("courses.startTime")}
                  />
                </label>
                <label className="field field--narrow">
                  <span>{t("courses.endTime")}</span>
                  <M3DateTimePicker
                    mode="time"
                    value={session.endTime}
                    onChange={(next) => updateSession(session.key, { endTime: next })}
                    required
                    aria-label={t("courses.endTime")}
                  />
                </label>
                <label className="field">
                  <span>{t("courses.classroom")}</span>
                  <input
                    value={session.classroom ?? ""}
                    onChange={(event) => updateSession(session.key, { classroom: event.target.value })}
                    maxLength={120}
                  />
                </label>
                <label className="field field--narrow">
                  <span>{t("courses.firstDate")}</span>
                  <M3DateTimePicker
                    mode="date"
                    value={session.firstDate ?? ""}
                    onChange={(next) => updateSession(session.key, { firstDate: next })}
                    aria-label={t("courses.firstDate")}
                  />
                </label>
                <label className="field field--narrow">
                  <span>{t("courses.lastDate")}</span>
                  <M3DateTimePicker
                    mode="date"
                    value={session.lastDate ?? ""}
                    onChange={(next) => updateSession(session.key, { lastDate: next })}
                    aria-label={t("courses.lastDate")}
                  />
                </label>
                <label className="field field--narrow">
                  <span>{t("courses.teachingWeeks")}</span>
                  <M3Select
                    value={weekMode(session.teachingWeeks)}
                    aria-label={t("courses.teachingWeeks")}
                    onChange={(next) => {
                      const mode = next as "all" | "odd" | "even" | "custom";
                      updateSession(session.key, {
                        teachingWeeks:
                          mode === "custom"
                            ? weekMode(session.teachingWeeks) === "custom"
                              ? session.teachingWeeks
                              : "1"
                            : mode,
                      });
                    }}
                    options={[
                      { value: "all", label: t("courses.weeksAll") },
                      { value: "odd", label: t("courses.weeksOdd") },
                      { value: "even", label: t("courses.weeksEven") },
                      { value: "custom", label: t("courses.weeksCustom") },
                    ]}
                  />
                </label>
                {weekMode(session.teachingWeeks) === "custom" && (
                  <label className="field field--narrow">
                    <span>{t("courses.weeksRange")}</span>
                    <input
                      value={session.teachingWeeks ?? ""}
                      onChange={(event) => updateSession(session.key, { teachingWeeks: event.target.value })}
                      placeholder={t("courses.weeksPlaceholder")}
                    />
                  </label>
                )}
                <button
                  type="button"
                  className="icon-button icon-button--small"
                  onClick={() => setSessions((current) => current.filter((item) => item.key !== session.key))}
                  aria-label={t("courses.removeSession")}
                  title={t("courses.removeSession")}
                  disabled={sessions.length === 1}
                >
                  <Icon name="trash" size={15} />
                </button>
              </div>
            ))}
          </div>

          {error && (
            <p className="form-error" role="alert">
              {error}
            </p>
          )}

          <footer className="dialog__actions">
            <button className="btn btn--text" type="button" onClick={onClose} disabled={busy}>
              {t("common.cancel")}
            </button>
            <button className="btn btn--filled" type="submit" disabled={busy}>
              {busy
                ? t("courses.savingCourse")
                : course
                  ? t("courses.saveCourseChanges")
                  : t("courses.createCourse")}
            </button>
          </footer>
        </form>
      </section>
    </div>,
    document.body,
  );
}
