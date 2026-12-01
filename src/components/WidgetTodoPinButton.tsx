import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Icon } from "./Icon";
import { usePreferences } from "../i18n";
import { winApi } from "../services/windowsApi";
import type { WidgetTodoConfig } from "../types";

let sharedConfig: WidgetTodoConfig | null = null;
const listeners = new Set<(config: WidgetTodoConfig) => void>();
let initStarted = false;

function broadcast(next: WidgetTodoConfig) {
  sharedConfig = next;
  for (const fn of listeners) fn(next);
}

function ensureInit() {
  if (initStarted) return;
  initStarted = true;
  void winApi
    .getDesktopWidgetTodoConfig()
    .then(broadcast)
    .catch(() => {});
  void listen<WidgetTodoConfig>("widget-todo-config-updated", (event) => {
    broadcast(event.payload);
  }).catch(() => {});
}

export function WidgetTodoPinButton({ todoId }: { todoId: string }) {
  const { t } = usePreferences();
  const [config, setConfig] = useState<WidgetTodoConfig | null>(sharedConfig);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    ensureInit();
    const handler = (next: WidgetTodoConfig) => setConfig(next);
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
      const saved = await winApi.setDesktopWidgetTodoConfig({
        ...config,
        pinnedIds: nextPinned,
      });
      broadcast(saved);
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
