import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Icon } from "./Icon";
import { usePreferences } from "../i18n";

interface TitleBarProps {
  semesterName?: string | null;
}

/** Custom window chrome. Only mounted for the Windows desktop build. */
export function TitleBar({ semesterName }: TitleBarProps) {
  const { t } = usePreferences();
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    document.body.classList.add("has-custom-titlebar");
    const win = getCurrentWindow();
    void win.isMaximized().then(setMaximized).catch(() => undefined);
    const onFocus = () => {
      void win.isMaximized().then(setMaximized).catch(() => undefined);
    };
    window.addEventListener("focus", onFocus);
    return () => {
      document.body.classList.remove("has-custom-titlebar");
      window.removeEventListener("focus", onFocus);
    };
  }, []);

  const toggleMaximize = () => {
    const win = getCurrentWindow();
    void win
      .toggleMaximize()
      .then(() => win.isMaximized().then(setMaximized).catch(() => undefined))
      .catch(() => undefined);
  };

  return (
    <header
      className="titlebar"
      data-tauri-drag-region
      onDoubleClick={(event) => {
        if ((event.target as HTMLElement).closest(".titlebar__controls")) return;
        toggleMaximize();
      }}
    >
      <div className="titlebar__brand" data-tauri-drag-region>
        <span className="titlebar__mark" aria-hidden="true">
          <Icon name="graduation" size={14} />
        </span>
        <span className="titlebar__title">
          {t("app.name")}
          {semesterName ? ` - ${semesterName}` : ""}
        </span>
      </div>
      <div className="titlebar__drag" data-tauri-drag-region />
      <div className="titlebar__controls">
        <button
          type="button"
          className="window-control"
          aria-label={t("window.minimize")}
          title={t("window.minimize")}
          onClick={() => void getCurrentWindow().minimize().catch(() => undefined)}
        >
          <Icon name="window-minimize" size={14} />
        </button>
        <button
          type="button"
          className="window-control"
          aria-label={maximized ? t("window.restore") : t("window.maximize")}
          title={maximized ? t("window.restore") : t("window.maximize")}
          onClick={toggleMaximize}
        >
          <Icon name={maximized ? "window-restore" : "window-maximize"} size={13} />
        </button>
        <button
          type="button"
          className="window-control window-control--close"
          aria-label={t("window.close")}
          title={t("window.close")}
          onClick={() => void getCurrentWindow().close().catch(() => undefined)}
        >
          <Icon name="close" size={14} />
        </button>
      </div>
    </header>
  );
}
