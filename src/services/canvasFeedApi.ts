import { invoke } from "@tauri-apps/api/core";
import type { CanvasFeedStatus, CanvasFeedSyncResult } from "../types";

export const canvasFeedApi = {
  getStatus: () => invoke<CanvasFeedStatus>("get_canvas_feed_status"),
  saveUrl: (url: string) => invoke<CanvasFeedStatus>("save_canvas_feed_url", { url }),
  clearUrl: () => invoke<CanvasFeedStatus>("clear_canvas_feed_url"),
  setRefreshMinutes: (minutes: number) =>
    invoke<CanvasFeedStatus>("set_canvas_feed_refresh_minutes", { minutes }),
  sync: () => invoke<CanvasFeedSyncResult>("sync_canvas_feed"),
};
