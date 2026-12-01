import { useCallback, useEffect, useState, type MouseEvent } from "react";
import { listen } from "@tauri-apps/api/event";
import { Icon, type IconName } from "./Icon";
import { usePreferences } from "../i18n";
import { winApi } from "../services/windowsApi";

/** Windows-only desktop widget controls. Never bundled into the Android app. */
export function DesktopWidgetControls() {
  const { t } = usePreferences();
  const [visible, setVisible] = useState(false);
  const [clickThrough, setClickThrough] = useState(false);
  const [busy, setBusy] = useState(false);

  const refresh = useCallback(async () => {
    const [isVisible, through] = await Promise.all([
      winApi.desktopWidgetVisible(),
      winApi.getDesktopWidgetClickThrough(),
    ]);
    setVisible(isVisible);
    setClickThrough(through);
  }, []);

  useEffect(() => {
    void refresh().catch(() => undefined);
    const onFocus = () => void refresh().catch(() => undefined);
    window.addEventListener("focus", onFocus);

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
    sub<boolean>("widget-click-through-updated", (next) => setClickThrough(next));

    return () => {
      disposed = true;
      window.removeEventListener("focus", onFocus);
      for (const stop of stops) stop();
    };
  }, [refresh]);

  const state = !visible ? "hidden" : clickThrough ? "through" : "interactive";
  const icon: IconName =
    state === "hidden" ? "monitor-off" : state === "through" ? "monitor-pointer" : "monitor";
  const label =
    state === "hidden"
      ? t("widget.stateHidden")
      : state === "through"
        ? t("widget.stateThrough")
        : t("widget.stateInteractive");
  const hint = t("widget.controlHint");

  const toggleVisible = () => {
    setBusy(true);
    void (visible ? winApi.hideDesktopWidget() : winApi.showDesktopWidget())
      .then((next) => setVisible(next))
      .catch((error) => window.alert(String(error)))
      .finally(() => setBusy(false));
  };

  const toggleClickThrough = (event: MouseEvent) => {
    event.preventDefault();
    if (!visible || busy) return;
    setBusy(true);
    void winApi
      .setDesktopWidgetClickThrough(!clickThrough)
      .then(setClickThrough)
      .catch((error) => window.alert(String(error)))
      .finally(() => setBusy(false));
  };

  return (
    <button
      type="button"
      className={`icon-button widget-state-control widget-state-control--${state}`}
      aria-pressed={visible}
      disabled={busy}
      aria-label={`${label}. ${hint}`}
      title={`${label}\n${hint}`}
      onClick={toggleVisible}
      onContextMenu={toggleClickThrough}
    >
      <Icon name={icon} size={19} />
    </button>
  );
}
