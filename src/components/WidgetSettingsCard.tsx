import { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Icon } from "./Icon";
import { M3Select } from "./M3Select";
import { M3Switch } from "./M3Switch";
import { formatDeadlineTime } from "../calendar/date";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import { winApi } from "../services/windowsApi";
import type {
  CanvasDeadline,
  WidgetCorner,
  WidgetLayer,
  WidgetMonitorInfo,
  WidgetOptions,
  WidgetTodoConfig,
  WidgetTodoMode,
} from "../types";

export function WidgetSettingsCard() {
  const { language, t } = usePreferences();
  const locale = language === "zh" ? "zh-CN" : "en-US";
  const [visible, setVisible] = useState(false);
  const [widgetOptions, setWidgetOptions] = useState<WidgetOptions>({
    alwaysOnTop: true,
    layer: "top",
    locked: false,
    compact: false,
    autoHideFullscreen: false,
  });
  const [monitors, setMonitors] = useState<WidgetMonitorInfo[]>([]);
  const [selectedMonitor, setSelectedMonitor] = useState<number | undefined>(undefined);
  const [todoConfig, setTodoConfig] = useState<WidgetTodoConfig>({
    mode: "hybrid",
    autoDays: 7,
    pinnedIds: [],
    syncContent: true,
  });
  const [deadlines, setDeadlines] = useState<CanvasDeadline[]>([]);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const loadAll = useCallback(async () => {
    try {
      const [isVisible, opts, monList, nextTodo, list] = await Promise.all([
        winApi.desktopWidgetVisible().catch(() => false),
        winApi.getDesktopWidgetOptions().catch(
          (): WidgetOptions => ({
            alwaysOnTop: true,
            layer: "top",
            locked: false,
            compact: false,
            autoHideFullscreen: false,
          }),
        ),
        winApi.listDesktopWidgetMonitors().catch(() => [] as WidgetMonitorInfo[]),
        winApi.getDesktopWidgetTodoConfig(),
        api.listCanvasDeadlines(false),
      ]);
      setVisible(isVisible);
      setWidgetOptions(opts);
      setMonitors(monList);
      setSelectedMonitor((prev) => {
        if (prev !== undefined && monList.some((m) => m.index === prev)) return prev;
        const preferred = monList.find((m) => m.isCurrent) ?? monList.find((m) => m.isPrimary) ?? monList[0];
        return preferred?.index;
      });
      setTodoConfig(nextTodo);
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
    sub<boolean>("widget-visibility-updated", (next) => setVisible(next));
    sub<WidgetOptions>("widget-options-updated", (next) => setWidgetOptions(next));
    sub<WidgetTodoConfig>("widget-todo-config-updated", (next) => setTodoConfig(next));
    sub("workspace-data-updated", () => {
      void api.listCanvasDeadlines(false).then((list) => {
        if (!disposed) setDeadlines(list);
      }).catch(() => {});
    });
    return () => {
      disposed = true;
      for (const stop of stops) stop();
    };
  }, [loadAll]);

  const activeTodos = useMemo(
    () => deadlines.filter((item) => !item.cancelled && !item.removed && item.submissionStatus !== "submitted"),
    [deadlines],
  );
  const pinnedSet = useMemo(() => new Set(todoConfig.pinnedIds), [todoConfig.pinnedIds]);

  const updateTodoConfig = async (patch: Partial<WidgetTodoConfig>) => {
    const draft: WidgetTodoConfig = { ...todoConfig, ...patch };
    setTodoConfig(draft);
    setError(null);
    try {
      const saved = await winApi.setDesktopWidgetTodoConfig(draft);
      setTodoConfig(saved);
    } catch (cause) {
      setError(errorMessage(cause));
    }
  };

  const togglePinTodo = (id: string) => {
    const nextPinned = pinnedSet.has(id)
      ? todoConfig.pinnedIds.filter((entry) => entry !== id)
      : [...todoConfig.pinnedIds, id];
    void updateTodoConfig({ pinnedIds: nextPinned });
  };

  const updateLayer = async (layer: WidgetLayer) => {
    const draft: WidgetOptions = { ...widgetOptions, layer, alwaysOnTop: layer === "top" };
    setWidgetOptions(draft);
    setError(null);
    try {
      const saved = await winApi.setDesktopWidgetOptions(draft);
      setWidgetOptions(saved);
    } catch (cause) {
      setError(errorMessage(cause));
    }
  };

  const toggleWidget = async () => {
    setBusy(true);
    setError(null);
    try {
      const next = visible ? await winApi.hideDesktopWidget() : await winApi.showDesktopWidget();
      setVisible(next);
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  };

  const snapCorner = async (corner: WidgetCorner) => {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await winApi.snapDesktopWidgetCorner(corner, monitors.length > 1 ? selectedMonitor : undefined);
      setVisible(true);
      setNotice(t("widget.snappedNotice"));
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

      {/* Position & Multi-monitor Corner Snapping */}
      <section className="settings-card settings-card--wide">
        <div className="settings-card__head settings-card__head--inline">
          <span className="settings-card__icon">
            <Icon name="corners" size={20} />
          </span>
          <div className="settings-card__title-wrap">
            <h2>{t("settings.widgetPositionTitle")}</h2>
            <p>{t("settings.widgetPositionBody")}</p>
          </div>
          <button
            type="button"
            className={`btn ${visible ? "btn--tonal" : "btn--filled"}`}
            disabled={busy}
            onClick={() => void toggleWidget()}
          >
            <Icon name={visible ? "monitor-off" : "monitor"} size={16} />
            {visible ? t("widget.hide") : t("settings.widgetShow")}
          </button>
        </div>

        <div className="widget-settings-position">
          <div className="widget-settings-layer-group">
            <span className="widget-settings-days__label">{t("settings.widgetLayerTitle")}</span>
            <div className="segmented segmented--three" role="radiogroup" aria-label={t("settings.widgetLayerTitle")}>
              {(
                [
                  ["desktop", "layer-desktop", t("widget.layerDesktop")],
                  ["normal", "layer-normal", t("widget.layerNormal")],
                  ["top", "pin-top", t("widget.layerTop")],
                ] as const
              ).map(([layer, icon, label]) => (
                <button
                  key={layer}
                  type="button"
                  role="radio"
                  aria-checked={widgetOptions.layer === layer}
                  className={`segmented__item${widgetOptions.layer === layer ? " is-active" : ""}`}
                  onClick={() => void updateLayer(layer)}
                >
                  <Icon name={icon} size={15} />
                  {label}
                </button>
              ))}
            </div>
          </div>

          {monitors.length > 1 && (
            <label className="field widget-settings-monitor-field">
              <span>{t("settings.widgetTargetMonitor")}</span>
              <M3Select
                value={String(selectedMonitor ?? 0)}
                onChange={(next) => setSelectedMonitor(Number(next))}
                aria-label={t("settings.widgetTargetMonitor")}
                options={monitors.map((mon) => ({
                  value: String(mon.index),
                  label: `${t("widget.displayLabel", {
                    index: mon.index + 1,
                    width: mon.width,
                    height: mon.height,
                    dpi: Math.round(mon.scaleFactor * 100),
                  })}${mon.isPrimary ? ` · ${t("widget.displayPrimary")}` : ""}`,
                }))}
              />
            </label>
          )}

          <div className="widget-settings-screen-frame" aria-label={t("widget.snapCorner")}>
            {(
              [
                ["top-left", "↖", t("widget.cornerTopLeft")],
                ["top-right", "↗", t("widget.cornerTopRight")],
                ["bottom-left", "↙", t("widget.cornerBottomLeft")],
                ["bottom-right", "↘", t("widget.cornerBottomRight")],
              ] as Array<[WidgetCorner, string, string]>
            ).map(([corner, arrow, label]) => (
              <button
                key={corner}
                type="button"
                className="btn btn--tonal widget-settings-corner-btn"
                disabled={busy}
                onClick={() => void snapCorner(corner)}
              >
                <span aria-hidden="true">{arrow}</span>
                <span>{label}</span>
              </button>
            ))}
          </div>

          {notice && (
            <div className="course-notice" role="status">
              <Icon name="check" size={16} />
              <span>{notice}</span>
            </div>
          )}
        </div>
      </section>

      {/* ToDo Display & Sync Settings */}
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
                aria-checked={todoConfig.mode === mode}
                className={`segmented__item${todoConfig.mode === mode ? " is-active" : ""}`}
                onClick={() => void updateTodoConfig({ mode })}
              >
                {label}
              </button>
            ))}
          </div>

          <div className="widget-settings-row">
            {todoConfig.mode !== "manual" && (
              <div className="widget-settings-days">
                <span className="widget-settings-days__label">
                  {t("widget.todoDays", { days: todoConfig.autoDays })}
                </span>
                <div className="widget-settings-stepper">
                  <button
                    type="button"
                    className="icon-button icon-button--small"
                    onClick={() => void updateTodoConfig({ autoDays: Math.max(1, todoConfig.autoDays - 1) })}
                    aria-label="-"
                  >
                    −
                  </button>
                  <input
                    type="number"
                    min={1}
                    max={60}
                    value={todoConfig.autoDays}
                    onChange={(event) => {
                      const parsed = Number(event.target.value);
                      if (Number.isFinite(parsed) && parsed >= 1 && parsed <= 60) {
                        void updateTodoConfig({ autoDays: parsed });
                      }
                    }}
                  />
                  <button
                    type="button"
                    className="icon-button icon-button--small"
                    onClick={() => void updateTodoConfig({ autoDays: Math.min(60, todoConfig.autoDays + 1) })}
                    aria-label="+"
                  >
                    +
                  </button>
                </div>
              </div>
            )}

            <div
              className="widget-settings-sync-toggle"
              onClick={() => void updateTodoConfig({ syncContent: !todoConfig.syncContent })}
            >
              <div>
                <strong>{t("widget.syncToggle")}</strong>
                <p>{t("settings.widgetSyncHint")}</p>
              </div>
              <M3Switch
                checked={todoConfig.syncContent}
                label={t("widget.syncToggle")}
                onChange={(checked) => void updateTodoConfig({ syncContent: checked })}
              />
            </div>
          </div>

          {todoConfig.mode !== "auto" && (
            <div className="widget-settings-picker">
              <div className="widget-settings-picker__head">
                <strong>{t("widget.todoPickItems")}</strong>
                <span className="status-badge">
                  {todoConfig.pinnedIds.filter((id) => activeTodos.some((item) => item.id === id)).length}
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
