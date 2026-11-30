import { useEffect, useState } from "react";
import { Icon } from "./Icon";
import { usePreferences } from "../i18n";
import { winApi } from "../services/windowsApi";

/** Windows-only desktop widget controls. Never bundled into the Android app. */
export function DesktopWidgetControls() {
  const { t } = usePreferences();
  const [clickThrough, setClickThrough] = useState(false);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let active = true;
    void winApi
      .getDesktopWidgetClickThrough()
      .then((enabled) => { if (active) setClickThrough(enabled); })
      .catch(() => undefined);
    return () => { active = false; };
  }, []);

  return (
    <>
      <button
        type="button"
        className="icon-button widget-through-control"
        aria-pressed={clickThrough}
        disabled={busy}
        aria-label={t("widget.clickThrough")}
        title={t("widget.clickThrough")}
        onClick={() => {
          setBusy(true);
          void winApi
            .setDesktopWidgetClickThrough(!clickThrough)
            .then(setClickThrough)
            .catch((error) => window.alert(String(error)))
            .finally(() => setBusy(false));
        }}
      >
        <span aria-hidden="true">{clickThrough ? "◉" : "◎"}</span>
      </button>
      <button
        type="button"
        className="icon-button"
        onClick={() => void winApi.toggleDesktopWidget()}
        aria-label={t("widget.toggle")}
        title={t("widget.toggle")}
      >
        <Icon name="monitor" size={19} />
      </button>
    </>
  );
}
