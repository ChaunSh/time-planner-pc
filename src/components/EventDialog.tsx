import { useEffect, useState, type FormEvent } from "react";
import { createPortal } from "react-dom";
import { Icon } from "./Icon";
import { M3DateTimePicker } from "./M3DateTimePicker";
import { M3Select } from "./M3Select";
import { M3Switch } from "./M3Switch";
import { useDialogLock } from "../hooks/useDialogLock";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import type { CalendarEvent, RepeatPattern } from "../types";

interface EventDialogProps {
  open: boolean;
  semesterId?: string | null;
  event?: CalendarEvent | null;
  initialDate?: Date;
  onClose: () => void;
  onSaved: (event: CalendarEvent) => void;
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

function toRfc3339(input: string, endOfDay: boolean): string {
  const dateOnly = /^\d{4}-\d{2}-\d{2}$/.test(input);
  const date = new Date(dateOnly ? `${input}T${endOfDay ? "23:59:59" : "00:00:00"}` : input);
  if (Number.isNaN(date.getTime())) throw new Error("Invalid date");
  const datePart = `${date.getFullYear()}-${`${date.getMonth() + 1}`.padStart(2, "0")}-${`${date.getDate()}`.padStart(2, "0")}`;
  const timePart = dateOnly
    ? endOfDay
      ? "23:59:59"
      : "00:00:00"
    : `${`${date.getHours()}`.padStart(2, "0")}:${`${date.getMinutes()}`.padStart(2, "0")}:00`;
  return `${datePart}T${timePart}${localOffset(date)}`;
}

export function EventDialog({
  open,
  semesterId,
  event,
  initialDate,
  onClose,
  onSaved,
}: EventDialogProps) {
  const { t } = usePreferences();
  useDialogLock(open);
  const initialStart = initialDate ?? new Date();
  const [title, setTitle] = useState("");
  const [eventType, setEventType] = useState("personal");
  const [allDay, setAllDay] = useState(false);
  const [start, setStart] = useState(() => toDateTimeInput(initialStart));
  const [end, setEnd] = useState(() => {
    const value = new Date(initialStart);
    value.setHours(value.getHours() + 1);
    return toDateTimeInput(value);
  });
  const [location, setLocation] = useState("");
  const [description, setDescription] = useState("");
  const [repeatPattern, setRepeatPattern] = useState<RepeatPattern>("none");
  const [repeatUntil, setRepeatUntil] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setError(null);
    if (event) {
      setTitle(event.title);
      setEventType(event.eventType);
      setAllDay(event.allDay);
      setStart(toDateTimeInput(new Date(event.startAt)));
      setEnd(toDateTimeInput(new Date(event.endAt)));
      setLocation(event.location ?? "");
      setDescription(event.description ?? "");
      setRepeatPattern((event.repeatPattern as RepeatPattern | null) ?? "none");
      setRepeatUntil(event.repeatUntil ?? "");
      return;
    }
    const base = initialDate ?? new Date();
    setTitle("");
    setEventType("personal");
    setAllDay(false);
    setStart(toDateTimeInput(base));
    const endValue = new Date(base);
    endValue.setHours(endValue.getHours() + 1);
    setEnd(toDateTimeInput(endValue));
    setLocation("");
    setDescription("");
    setRepeatPattern("none");
    setRepeatUntil("");
  }, [open, initialDate, event]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (keyboardEvent: KeyboardEvent) => {
      if (keyboardEvent.key === "Escape" && !busy) onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, busy, onClose]);

  if (!open) return null;

  const submit = async (submitEvent: FormEvent) => {
    submitEvent.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const payload = {
        semesterId: semesterId ?? null,
        title,
        description: description || null,
        location: location || null,
        startAt: toRfc3339(allDay ? start.slice(0, 10) : start, false),
        endAt: toRfc3339(allDay ? end.slice(0, 10) : end, allDay),
        allDay,
        eventType,
        repeatPattern: repeatPattern === "none" ? null : repeatPattern,
        repeatUntil: repeatPattern === "none" ? null : repeatUntil.trim() || null,
        courseId: event?.courseId ?? null,
      };
      const saved = event
        ? await api.updateEvent({ ...payload, id: event.id })
        : await api.createEvent(payload);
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
      onMouseDown={(mouseEvent) => {
        if (mouseEvent.target === mouseEvent.currentTarget && !busy) onClose();
      }}
    >
      <section
        className="dialog dialog--calendar"
        role="dialog"
        aria-modal="true"
        aria-labelledby="event-dialog-title"
      >
        <header className="dialog__header">
          <div>
            <span className="dialog__icon dialog__icon--secondary">
              <Icon name="calendar" size={22} />
            </span>
            <h2 id="event-dialog-title">{event ? t("calendar.editEvent") : t("calendar.addEvent")}</h2>
            <p>{event ? t("calendar.editEventHint") : t("calendar.eventHint")}</p>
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
            <span>{t("calendar.eventTitle")}</span>
            <input
              value={title}
              onChange={(inputEvent) => setTitle(inputEvent.target.value)}
              required
              maxLength={200}
              autoFocus
            />
          </label>

          <div className="field-row">
            <label className="field">
              <span>{t("calendar.eventType")}</span>
              <M3Select
                value={eventType}
                onChange={setEventType}
                aria-label={t("calendar.eventType")}
                options={[
                  { value: "personal", label: t("calendar.typePersonal") },
                  { value: "activity", label: t("calendar.typeActivity") },
                  { value: "course", label: t("calendar.typeCourse") },
                  { value: "deadline", label: t("calendar.typeDeadline") },
                  { value: "exam", label: t("calendar.typeExam") },
                ]}
              />
            </label>
            <div
              className="field field--checkbox switch-inline-row"
              onClick={() => setAllDay((prev) => !prev)}
            >
              <span>{t("calendar.allDay")}</span>
              <M3Switch
                checked={allDay}
                label={t("calendar.allDay")}
                onChange={setAllDay}
              />
            </div>
          </div>

          <div className="field-row">
            <label className="field">
              <span>{t("calendar.start")}</span>
              <M3DateTimePicker
                mode={allDay ? "date" : "datetime-local"}
                value={allDay ? start.slice(0, 10) : start}
                onChange={(next) => setStart(allDay ? `${next}T00:00` : next)}
                required
                aria-label={t("calendar.start")}
              />
            </label>
            <label className="field">
              <span>{t("calendar.end")}</span>
              <M3DateTimePicker
                mode={allDay ? "date" : "datetime-local"}
                value={allDay ? end.slice(0, 10) : end}
                onChange={(next) => setEnd(allDay ? `${next}T23:59` : next)}
                required
                aria-label={t("calendar.end")}
              />
            </label>
          </div>

          {(eventType === "activity" || repeatPattern !== "none") && (
            <div className="field-row">
              <label className="field">
                <span>{t("activities.repeat")}</span>
                <M3Select
                  value={repeatPattern}
                  onChange={(next) => setRepeatPattern(next as RepeatPattern)}
                  aria-label={t("activities.repeat")}
                  options={[
                    { value: "none", label: t("activities.repeatNone") },
                    { value: "weekly", label: t("activities.repeatWeekly") },
                    { value: "odd", label: t("activities.repeatOdd") },
                    { value: "even", label: t("activities.repeatEven") },
                  ]}
                />
              </label>
              {repeatPattern !== "none" && (
                <label className="field">
                  <span>{t("activities.repeatUntil")}</span>
                  <M3DateTimePicker
                    mode="date"
                    value={repeatUntil}
                    onChange={setRepeatUntil}
                    aria-label={t("activities.repeatUntil")}
                  />
                </label>
              )}
            </div>
          )}

          <label className="field">
            <span>{t("calendar.location")}</span>
            <input
              value={location}
              onChange={(inputEvent) => setLocation(inputEvent.target.value)}
              maxLength={200}
            />
          </label>

          <label className="field">
            <span>{t("calendar.description")}</span>
            <textarea
              className="field-textarea"
              value={description}
              onChange={(inputEvent) => setDescription(inputEvent.target.value)}
              rows={3}
              maxLength={2000}
            />
          </label>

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
                ? t("calendar.creatingEvent")
                : event
                  ? t("calendar.saveEvent")
                  : t("calendar.createEvent")}
            </button>
          </footer>
        </form>
      </section>
    </div>,
    document.body,
  );
}
