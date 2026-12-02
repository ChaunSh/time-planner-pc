import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Icon } from "./Icon";
import { M3Switch } from "./M3Switch";
import { formatDeadlineTime } from "../calendar/date";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import {
  getAndroidWidgetConfig,
  setAndroidWidgetConfig,
  updateAndroidWidget,
} from "../widget/android";
import type {
  AndroidWidgetConfig,
  AndroidWidgetStatus,
  CanvasDeadline,
  WidgetTodoMode,
} from "../types";

export function AndroidWidgetSettingsCard() {
  const { language, t } = usePreferences();
  const locale = language === "zh" ? "zh-CN" : "en-US";
  const [status, setStatus] = useState<AndroidWidgetStatus>({ count: 0, canPin: false });
  const [config, setConfig] = useState<AndroidWidgetConfig>({
    mode: "hybrid",
    autoDays: 7,
    pinnedIds: [],
    syncContent: true,
    compact: false,
  });
  const [deadlines, setDeadlines] = useState<CanvasDeadline[]>([]);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const loadAll = useCallback(async () => {
    try {
      const [widgetStatus, widgetConfig, list] = await Promise.all([
        invoke<AndroidWidgetStatus>("android_widget_status").catch(() => ({ count: 0, canPin: false })),
        getAndroidWidgetConfig(),
        api.listCanvasDeadlines(false),
      ]);
      setStatus(widgetStatus);
      setConfig(widgetConfig);
      setDeadlines(list);
      setError(null);
    } catch (cause) {
      setError(errorMessage(cause));
    }
  }, []);

  useEffect(() => {
    void loadAll();
    let disposed = false;
    const stops: Array<() => void> = [];
    const sub = <T,>(event: string, fn: (payload: T) => void) => {
      void listen<T>(event, (ev) => {
        if (!disposed) fn(ev.payload);
      })
        .then((stop) => {
          if (disposed) stop();
          else stops.push(stop);
        })
        .catch(() => {});
    };
    sub<AndroidWidgetConfig>("android-widget-config-updated", (next) => setConfig(next));
    sub("workspace-data-updated", () => {
      void api.listCanvasDeadlines(false).then((list) => {
        if (!disposed) setDeadlines(list);
      }).catch(() => {});
    });
    const onVisible = () => {
      if (document.visibilityState === "visible") {
        void invoke<AndroidWidgetStatus>("android_widget_status")
          .then((next) => {
            if (!disposed) setStatus(next);
          })
          .catch(() => {});
      }
    };
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      disposed = true;
      for (const stop of stops) stop();
      document.removeEventListener("visibilitychange", onVisible);
    };
  }, [loadAll]);

  const activeTodos = useMemo(
    () => deadlines.filter((item) => !item.cancelled && !item.removed && item.submissionStatus !== "submitted"),
    [deadlines],
  );
  const pinnedSet = useMemo(() => new Set(config.pinnedIds), [config.pinnedIds]);

  const updateConfig = async (patch: Partial<AndroidWidgetConfig>) => {
    const draft: AndroidWidgetConfig = { ...config, ...patch };
    setConfig(draft);
    setError(null);
    try {
      const saved = await setAndroidWidgetConfig(draft);
      setConfig(saved);
      await updateAndroidWidget(locale, true);
    } catch (cause) {
      setError(errorMessage(cause));
    }
  };

  const togglePinTodo = (id: string) => {
    const nextPinned = pinnedSet.has(id)
      ? config.pinnedIds.filter((entry) => entry !== id)
      : [...config.pinnedIds, id];
    void updateConfig({ pinnedIds: nextPinned });
  };

  const handlePinWidget = async () => {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const requested = await invoke<boolean>("request_pin_android_widget");
      setNotice(requested ? t("widget.androidPinRequested") : t("widget.androidPinManualHint"));
      const nextStatus = await invoke<AndroidWidgetStatus>("android_widget_status").catch(() => status);
      setStatus(nextStatus);
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  };

  const handleManualRefresh = async () => {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await updateAndroidWidget(locale, true);
      setNotice(t("widget.androidRefreshed"));
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      {error && (
        <div className="banner banner--error" role="alert">
          <span>{error}</span>
        </div>
      )}

      <section className="settings-card settings-card--wide">
        <div className="settings-card__head settings-card__head--inline">
          <span className="settings-card__icon">
            <Icon name="monitor" size={20} />
          </span>
          <div className="settings-card__title-wrap">
            <h2>{t("settings.androidWidgetTitle")}</h2>
            <p>{t("settings.androidWidgetBody")}</p>
          </div>
          <span className={`status-badge${status.count > 0 ? " status-badge--primary" : ""}`}>
            {status.count > 0
              ? t("widget.androidPlacedCount", { count: status.count })
              : t("widget.androidNotPlaced")}
          </span>
        </div>

        <div className="widget-settings-position">
          <div className="mail-retention-actions">
            {status.canPin && (
              <button
                type="button"
                className="btn btn--filled"
                disabled={busy}
                onClick={() => void handlePinWidget()}
              >
                <Icon name="plus" size={16} />
                {t("widget.androidPinButton")}
              </button>
            )}
            <button
              type="button"
              className="btn btn--tonal"
              disabled={busy}
              onClick={() => void handleManualRefresh()}
            >
              <Icon name="refresh" size={16} />
              {t("widget.manualRefresh")}
            </button>
          </div>

          {!status.canPin && (
            <p className="rail-muted">{t("widget.androidPinManualHint")}</p>
          )}

          <div
            className="widget-settings-sync-toggle"
            onClick={() => void updateConfig({ compact: !config.compact })}
          >
            <div>
              <strong>{t("widget.compact")}</strong>
              <p>{t("settings.androidWidgetCompactHint")}</p>
            </div>
            <M3Switch
              checked={config.compact}
              label={t("widget.compact")}
              onChange={(checked) => void updateConfig({ compact: checked })}
            />
          </div>

          {notice && (
            <div className="course-notice" role="status">
              <Icon name="check" size={16} />
              <span>{notice}</span>
            </div>
          )}
        </div>
      </section>

      <section className="settings-card settings-card--wide">
        <div className="settings-card__head">
          <span className="settings-card__icon settings-card__icon--secondary">
            <Icon name="list-check" size={20} />
          </span>
          <div>
            <h2>{t("settings.widgetTodoTitle")}</h2>
            <p>{t("settings.widgetTodoBody")}</p>
          </div>
        </div>

        <div className="widget-settings-todo">
          <div className="segmented segmented--three" role="radiogroup" aria-label={t("settings.widgetTodoTitle")}>
            {(
              [
                ["auto", t("widget.todoModeAuto")],
                ["manual", t("widget.todoModeManual")],
                ["hybrid", t("widget.todoModeHybrid")],
              ] as Array<[WidgetTodoMode, string]>
            ).map(([mode, label]) => (
              <button
                key={mode}
                type="button"
                role="radio"
                aria-checked={config.mode === mode}
                className={`segmented__item${config.mode === mode ? " is-active" : ""}`}
                onClick={() => void updateConfig({ mode })}
              >
                {label}
              </button>
            ))}
          </div>

          <div className="widget-settings-row">
            {config.mode !== "manual" && (
              <div className="widget-settings-days">
                <span className="widget-settings-days__label">
                  {t("widget.todoDays", { days: config.autoDays })}
                </span>
                <div className="widget-settings-stepper">
                  <button
                    type="button"
                    className="icon-button icon-button--small"
                    onClick={() => void updateConfig({ autoDays: Math.max(1, config.autoDays - 1) })}
                    aria-label="-"
                  >
                    −
                  </button>
                  <input
                    type="number"
                    min={1}
                    max={60}
                    value={config.autoDays}
                    onChange={(event) => {
                      const parsed = Number(event.target.value);
                      if (Number.isFinite(parsed) && parsed >= 1 && parsed <= 60) {
                        void updateConfig({ autoDays: parsed });
                      }
                    }}
                  />
                  <button
                    type="button"
                    className="icon-button icon-button--small"
                    onClick={() => void updateConfig({ autoDays: Math.min(60, config.autoDays + 1) })}
                    aria-label="+"
                  >
                    +
                  </button>
                </div>
              </div>
            )}

            <div
              className="widget-settings-sync-toggle"
              onClick={() => void updateConfig({ syncContent: !config.syncContent })}
            >
              <div>
                <strong>{t("widget.syncToggle")}</strong>
                <p>{t("settings.widgetSyncHint")}</p>
              </div>
              <M3Switch
                checked={config.syncContent}
                label={t("widget.syncToggle")}
                onChange={(checked) => void updateConfig({ syncContent: checked })}
              />
            </div>
          </div>

          {config.mode !== "auto" && (
            <div className="widget-settings-picker">
              <div className="widget-settings-picker__head">
                <strong>{t("widget.todoPickItems")}</strong>
                <span className="status-badge">
                  {config.pinnedIds.filter((id) => activeTodos.some((item) => item.id === id)).length}
                </span>
              </div>
              {activeTodos.length === 0 ? (
                <p className="rail-muted">{t("widget.todoEmpty")}</p>
              ) : (
                <div className="widget-settings-picker__list">
                  {activeTodos.map((item) => {
                    const due = item.plannedAt ?? item.dueOverrideAt ?? item.dueAt;
                    return (
                      <label key={item.id} className="widget-settings-picker__item">
                        <input
                          type="checkbox"
                          checked={pinnedSet.has(item.id)}
                          onChange={() => togglePinTodo(item.id)}
                        />
                        <span className="widget-settings-picker__title">{item.title}</span>
                        {item.courseName && <span className="status-badge">{item.courseName}</span>}
                        {due && (
                          <time className="widget-settings-picker__due">
                            {formatDeadlineTime(due, item.allDay && !item.plannedAt, locale)}
                          </time>
                        )}
                      </label>
                    );
                  })}
                </div>
              )}
            </div>
          )}
        </div>
      </section>
    </>
  );
}
