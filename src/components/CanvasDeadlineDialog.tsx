import { useEffect, useState } from "react";
import { Icon } from "./Icon";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import type { CanvasDeadline } from "../types";

interface CanvasDeadlineDialogProps {
  open: boolean;
  deadline: CanvasDeadline | null;
  onClose: () => void;
  onSaved: () => Promise<void> | void;
}

function localInputValue(value: string | null | undefined, allDay: boolean): string {
  if (!value) return "";
  const date = new Date(
    /^\d{4}-\d{2}-\d{2}$/.test(value)
      ? `${value}T${allDay ? "23:59" : "00:00"}`
      : value,
  );
  if (Number.isNaN(date.getTime())) return "";
  const pad = (part: number) => String(part).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

function isoFromInput(value: string): string | null {
  if (!value.trim()) return null;
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? null : date.toISOString();
}

export function CanvasDeadlineDialog({ open, deadline, onClose, onSaved }: CanvasDeadlineDialogProps) {
  const { t } = usePreferences();
  const [dueInput, setDueInput] = useState("");
  const [plannedInput, setPlannedInput] = useState("");
  const [useFeedDue, setUseFeedDue] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open || !deadline) return;
    setUseFeedDue(!deadline.dueOverrideAt);
    setDueInput(localInputValue(deadline.dueOverrideAt ?? deadline.dueAt, deadline.allDay));
    setPlannedInput(localInputValue(deadline.plannedAt, false));
    setError(null);
  }, [open, deadline]);

  if (!open || !deadline) return null;

  const save = async () => {
    const dueOverride = useFeedDue ? null : isoFromInput(dueInput);
    const planned = isoFromInput(plannedInput);
    if (!useFeedDue && !dueOverride) {
      setError(t("canvas.invalidRealTime"));
      return;
    }
    if (planned) {
      const due = new Date(dueOverride ?? deadline.dueAt ?? "");
      if (Number.isNaN(due.getTime())) {
        setError(t("canvas.planningNeedsDeadline"));
        return;
      }
      if (new Date(planned) >= due) {
        setError(t("canvas.planningBeforeDeadline"));
        return;
      }
    }
    setBusy(true);
    setError(null);
    try {
      await api.setCanvasDeadlineTimes(deadline.id, dueOverride, planned);
      await onSaved();
      onClose();
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="dialog-backdrop" role="presentation" onClick={onClose}>
      <section
        className="dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="canvas-deadline-dialog-title"
        onClick={(event) => event.stopPropagation()}
      >
        <header className="dialog__header">
          <div>
            <span className="eyebrow">
              <span className="eyebrow__dot" />
              {t("canvas.deadlineTimes")}
            </span>
            <h2 id="canvas-deadline-dialog-title">{deadline.title}</h2>
            <p>{t("canvas.deadlineTimesHelp")}</p>
          </div>
          <button className="icon-button icon-button--small" type="button" onClick={onClose} aria-label={t("common.close")}>
            <Icon name="close" size={17} />
          </button>
        </header>

        <div className="dialog__form">
          <label className="field field--checkbox">
            <input
              type="checkbox"
              checked={useFeedDue}
              onChange={(event) => {
                setUseFeedDue(event.target.checked);
                if (event.target.checked) setDueInput(localInputValue(deadline.dueAt, deadline.allDay));
              }}
            />
            <span>{t("canvas.useFeedDue")}</span>
          </label>

          <label className="field">
            <span>{t("canvas.realDue")}</span>
            <input
              type="datetime-local"
              value={dueInput}
              disabled={useFeedDue}
              onChange={(event) => setDueInput(event.target.value)}
            />
          </label>

          <label className="field">
            <span>{t("canvas.plannedTime")}</span>
            <input
              type="datetime-local"
              value={plannedInput}
              onChange={(event) => setPlannedInput(event.target.value)}
            />
          </label>
          <p className="rail-muted">{t("canvas.plannedHint")}</p>

          {error && <p className="form-error" role="alert">{error}</p>}

          <div className="dialog__actions">
            <button className="btn btn--text" type="button" onClick={onClose} disabled={busy}>
              {t("common.cancel")}
            </button>
            <button className="btn btn--filled" type="button" onClick={() => void save()} disabled={busy}>
              {t("common.save")}
            </button>
          </div>
        </div>
      </section>
    </div>
  );
}
