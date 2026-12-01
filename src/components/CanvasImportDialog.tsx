import { useEffect, useState, type FormEvent } from "react";
import { createPortal } from "react-dom";
import { Icon } from "./Icon";
import { useDialogLock } from "../hooks/useDialogLock";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import type { CanvasImportSummary, CanvasParseResult } from "../types";

interface CanvasImportDialogProps {
  open: boolean;
  onClose: () => void;
  onImported: (summary: CanvasImportSummary) => void;
}

function formatDue(value: string | null | undefined, allDay: boolean, locale: string): string {
  if (!value) return "—";
  const date = new Date(allDay ? `${value}T00:00:00` : value);
  if (Number.isNaN(date.getTime())) return value;
  return new Intl.DateTimeFormat(locale, {
    month: "short",
    day: "numeric",
    ...(allDay ? {} : { hour: "2-digit", minute: "2-digit", hour12: false }),
  }).format(date);
}

export function CanvasImportDialog({ open, onClose, onImported }: CanvasImportDialogProps) {
  const { language, t } = usePreferences();
  useDialogLock(open);
  const locale = language === "zh" ? "zh-CN" : "en-US";
  const [text, setText] = useState("");
  const [result, setResult] = useState<CanvasParseResult | null>(null);
  const [parsing, setParsing] = useState(false);
  const [importing, setImporting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setError(null);
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !parsing && !importing) onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, parsing, importing, onClose]);

  if (!open) return null;

  const parse = async () => {
    setParsing(true);
    setError(null);
    setResult(null);
    try {
      setResult(await api.parseCanvasIcs(text));
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setParsing(false);
    }
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!result) return;
    setImporting(true);
    setError(null);
    try {
      const summary = await api.importCanvasIcs(text);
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
      onMouseDown={(mouseEvent) => {
        if (mouseEvent.target === mouseEvent.currentTarget && !parsing && !importing) onClose();
      }}
    >
      <section
        className="dialog dialog--wide dialog--canvas"
        role="dialog"
        aria-modal="true"
        aria-labelledby="canvas-dialog-title"
      >
        <header className="dialog__header">
          <div>
            <span className="dialog__icon dialog__icon--tertiary">
              <Icon name="clock" size={22} />
            </span>
            <h2 id="canvas-dialog-title">{t("canvas.importTitle")}</h2>
            <p>{t("canvas.importHint")}</p>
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
            <span>{t("canvas.importIcs")}</span>
            <textarea
              className="sis-textarea"
              value={text}
              onChange={(inputEvent) => {
                setText(inputEvent.target.value);
                setResult(null);
              }}
              placeholder={t("canvas.pastePlaceholder")}
              rows={8}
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
              {parsing ? t("canvas.parsing") : t("canvas.parse")}
            </button>
            {result && (
              <span className="parse-summary">
                {t("canvas.parseSummary", { count: result.events.length })}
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
              <div className="sis-course-preview-list">
                {result.events.map((event) => (
                  <article key={event.uid} className="sis-course-preview">
                    <div className="sis-course-preview__head">
                      <div>
                        <strong>{event.courseName ?? "Canvas"}</strong>
                        <h3>{event.title}</h3>
                      </div>
                      <span className={`status-badge${event.cancelled ? " status-badge--error" : ""}`}>
                        {event.cancelled ? t("canvas.cancelled") : t("canvas.import")}
                      </span>
                    </div>
                    <p className="sis-course-preview__meta">
                      {t("canvas.due")}: {formatDue(event.dueAt, event.allDay, locale)}
                      {event.allDay ? ` · ${t("canvas.allDay")}` : ""}
                      {event.timezone ? ` · ${event.timezone}` : ""}
                    </p>
                  </article>
                ))}
              </div>

              <div className="sis-warning-box">
                <div className="sis-warning-box__head">
                  <Icon name="shield" size={16} />
                  <strong>{t("canvas.warnings")}</strong>
                  <span className="count-badge">{result.warnings.length}</span>
                </div>
                {result.warnings.length === 0 ? (
                  <p>{t("canvas.noWarnings")}</p>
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
              disabled={!result || importing || parsing}
            >
              {importing ? t("canvas.importing") : t("canvas.import")}
            </button>
          </footer>
        </form>
      </section>
    </div>,
    document.body,
  );
}
