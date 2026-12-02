import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Icon } from "./Icon";
import { usePreferences } from "../i18n";
import {
  getAndroidWidgetConfig,
  setAndroidWidgetConfig,
  updateAndroidWidget,
} from "../widget/android";
import type { AndroidWidgetConfig } from "../types";

let sharedConfig: AndroidWidgetConfig | null = null;
const listeners = new Set<(config: AndroidWidgetConfig) => void>();
let initStarted = false;

function broadcast(next: AndroidWidgetConfig) {
  sharedConfig = next;
  for (const fn of listeners) fn(next);
}

function ensureInit() {
  if (initStarted) return;
  initStarted = true;
  void getAndroidWidgetConfig().then(broadcast).catch(() => {});
  void listen<AndroidWidgetConfig>("android-widget-config-updated", (event) => {
    broadcast(event.payload);
  }).catch(() => {});
}

export function AndroidWidgetTodoPinButton({ todoId }: { todoId: string }) {
  const { language, t } = usePreferences();
  const [config, setConfig] = useState<AndroidWidgetConfig | null>(sharedConfig);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    ensureInit();
    const handler = (next: AndroidWidgetConfig) => setConfig(next);
    listeners.add(handler);
    if (sharedConfig) setConfig(sharedConfig);
    return () => {
      listeners.delete(handler);
    };
  }, []);

  if (!config) return null;
  const pinned = config.pinnedIds.includes(todoId);

  const toggle = async () => {
    if (busy) return;
    setBusy(true);
    try {
      const nextPinned = pinned
        ? config.pinnedIds.filter((id) => id !== todoId)
        : [...config.pinnedIds, todoId];
      const saved = await setAndroidWidgetConfig({
        ...config,
        pinnedIds: nextPinned,
      });
      broadcast(saved);
      void updateAndroidWidget(language === "zh" ? "zh-CN" : "en-US", true).catch(() => {});
    } finally {
      setBusy(false);
    }
  };

  return (
    <button
      type="button"
      className={`icon-button icon-button--small deadline-pin-btn${pinned ? " is-pinned" : ""}`}
      disabled={busy}
      aria-pressed={pinned}
      aria-label={pinned ? t("todo.unpinFromWidget") : t("todo.pinToWidget")}
      title={pinned ? t("todo.unpinFromWidget") : t("todo.pinToWidget")}
      onClick={() => void toggle()}
    >
      <Icon name="pin-top" size={15} />
    </button>
  );
}
