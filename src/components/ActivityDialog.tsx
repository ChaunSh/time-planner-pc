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

interface ActivityDialogProps {
  open: boolean;
  semesterId?: string | null;
  activity?: CalendarEvent | null;
  onClose: () => void;
  onSaved: (saved: CalendarEvent) => void;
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

export function ActivityDialog({
  open,
  semesterId,
  activity,
  onClose,
  onSaved,
}: ActivityDialogProps) {
  const { t } = usePreferences();
  useDialogLock(open);

  const [title, setTitle] = useState("");
  const [allDay, setAllDay] = useState(false);
  const [start, setStart] = useState(() => toDateTimeInput(new Date()));
  const [end, setEnd] = useState(() => {
    const value = new Date();
    value.setHours(value.getHours() + 1);
    return toDateTimeInput(value);
  });
  const [location, setLocation] = useState("");
  const [repeatPattern, setRepeatPattern] = useState<RepeatPattern>("none");
  const [repeatUntil, setRepeatUntil] = useState("");
  const [notes, setNotes] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setError(null);
    if (activity) {
      setTitle(activity.title);
      setAllDay(activity.allDay);
      setStart(toDateTimeInput(new Date(activity.startAt)));
      setEnd(toDateTimeInput(new Date(activity.endAt)));
      setLocation(activity.location ?? "");
      setRepeatPattern((activity.repeatPattern as RepeatPattern | null) ?? "none");
      setRepeatUntil(activity.repeatUntil ?? "");
      setNotes(activity.description ?? "");
      return;
    }
    const base = new Date();
    base.setMinutes(0, 0, 0);
    base.setHours(base.getHours() + 1);
    const endValue = new Date(base);
    endValue.setHours(endValue.getHours() + 1);
    setTitle("");
    setAllDay(false);
    setStart(toDateTimeInput(base));
    setEnd(toDateTimeInput(endValue));
    setLocation("");
    setRepeatPattern("none");
    setRepeatUntil("");
    setNotes("");
  }, [open, activity]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !busy) onClose();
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
        description: notes || null,
        location: location || null,
        startAt: toRfc3339(allDay ? start.slice(0, 10) : start, false),
        endAt: toRfc3339(allDay ? end.slice(0, 10) : end, allDay),
        allDay,
        eventType: "activity",
        repeatPattern: repeatPattern === "none" ? null : repeatPattern,
        repeatUntil: repeatPattern === "none" ? null : repeatUntil.trim() || null,
        courseId: null,
      };
      const saved = activity
        ? await api.updateEvent({ ...payload, id: activity.id })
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
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !busy) onClose();
      }}
    >
      <section
        className="dialog dialog--calendar"
        role="dialog"
        aria-modal="true"
        aria-labelledby="activity-dialog-title"
      >
        <header className="dialog__header">
          <div>
            <span className="dialog__icon dialog__icon--secondary">
              <Icon name="flag" size={22} />
            </span>
            <h2 id="activity-dialog-title">
              {activity ? t("activities.edit") : t("activities.add")}
            </h2>
            <p>{t("activities.hint")}</p>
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
            <span>{t("activities.name")}</span>
            <input
              value={title}
              onChange={(event) => setTitle(event.target.value)}
              placeholder={t("activities.namePlaceholder")}
              required
              maxLength={200}
              autoFocus
            />
          </label>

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

          {repeatPattern !== "none" && (
            <label className="field">
              <span>{t("activities.repeatUntil")}</span>
              <M3DateTimePicker
                mode="date"
                value={repeatUntil}
                onChange={setRepeatUntil}
                aria-label={t("activities.repeatUntil")}
              />
              <small className="rail-muted">{t("activities.repeatUntilHint")}</small>
            </label>
          )}

          <label className="field">
            <span>{t("activities.location")}</span>
            <input
              value={location}
              onChange={(event) => setLocation(event.target.value)}
              maxLength={200}
            />
          </label>

          <label className="field">
            <span>{t("activities.notes")}</span>
            <textarea
              className="field-textarea"
              value={notes}
              onChange={(event) => setNotes(event.target.value)}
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
            <button className="btn btn--filled" type="submit" disabled={busy || !title.trim()}>
              {busy ? t("common.loading") : t("common.save")}
            </button>
          </footer>
        </form>
      </section>
    </div>,
    document.body,
  );
}
