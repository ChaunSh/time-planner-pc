// Windows-only IPC wrappers.
//
// Imported exclusively from components reachable through `@platform` when the
// build target is Windows. The Android bundle resolves `@platform` to a module
// that never imports this file, so mail, AI, Canvas credential and desktop
// widget command names are absent from the Android application bundle.

import { invoke } from "@tauri-apps/api/core";
import type {
  ActivitySuggestion,
  AiAnalysisResult,
  AiClassification,
  AiCleanupSummary,
  AiConfig,
  AiRun,
  AnalyzeTextInput,
  CachedMailSummary,
  CanvasFeedStatus,
  CanvasFeedSyncResult,
  CreateEventInput,
  MailServiceStatus,
  SetAiConfigInput,
  WidgetCorner,
  WidgetMonitorInfo,
  WidgetOptions,
  WidgetTodoConfig,
} from "../types";

export const winApi = {
  openExternalUrl: (url: string) => invoke<void>("open_external_url", { url }),
  startMailService: () => invoke<Record<string, unknown>>("start_mail_service"),
  stopMailService: () => invoke<Record<string, unknown>>("stop_mail_service"),
  mailServiceStatus: () => invoke<MailServiceStatus>("mail_service_status"),
  mailAutostartStatus: () => invoke<boolean>("mail_autostart_status"),
  setMailAutostart: (enabled: boolean) => invoke<boolean>("set_mail_autostart", { enabled }),
  appAutostartStatus: () => invoke<boolean>("app_autostart_status"),
  setAppAutostart: (enabled: boolean) => invoke<boolean>("set_app_autostart", { enabled }),
  mailServiceCall: <T,>(method: string, params: Record<string, unknown> = {}) =>
    invoke<T>("mail_service_call", { method, params }),

  getAiConfig: () => invoke<AiConfig>("get_ai_config"),
  setAiConfig: (input: SetAiConfigInput) => invoke<AiConfig>("set_ai_config", { input }),
  analyzeText: (input: AnalyzeTextInput) => invoke<AiAnalysisResult>("analyze_text", { input }),
  listActivitySuggestions: (status?: string) =>
    invoke<ActivitySuggestion[]>("list_activity_suggestions", { status }),
  acceptActivitySuggestion: (suggestionId: string) =>
    invoke<ActivitySuggestion>("accept_activity_suggestion", { suggestionId }),
  acceptActivitySuggestionEdit: (suggestionId: string, input: CreateEventInput) =>
    invoke<ActivitySuggestion>("accept_activity_suggestion_edit", { suggestionId, input }),
  rejectActivitySuggestion: (suggestionId: string) =>
    invoke<ActivitySuggestion>("reject_activity_suggestion", { suggestionId }),
  listAiRuns: (limit = 20) => invoke<AiRun[]>("list_ai_runs", { limit }),
  listAiClassifications: () => invoke<AiClassification[]>("list_ai_classifications"),
  cleanupAiData: (retentionDays: number) =>
    invoke<AiCleanupSummary>("cleanup_ai_data", { retentionDays }),
  listCachedMail: () => invoke<{ emails: CachedMailSummary[] }>("list_cached_mail"),
  analyzeCachedEmail: (uid: string) => invoke<AiAnalysisResult>("analyze_cached_email", { uid }),
  listAnalyzedEmailUids: () => invoke<string[]>("list_analyzed_email_uids"),

  showDesktopWidget: () => invoke<boolean>("show_desktop_widget"),
  hideDesktopWidget: () => invoke<boolean>("hide_desktop_widget"),
  toggleDesktopWidget: () => invoke<boolean>("toggle_desktop_widget"),
  desktopWidgetVisible: () => invoke<boolean>("desktop_widget_visible"),
  getDesktopWidgetOptions: () => invoke<WidgetOptions>("get_desktop_widget_options"),
  setDesktopWidgetOptions: (options: WidgetOptions) =>
    invoke<WidgetOptions>("set_desktop_widget_options", { options }),
  getDesktopWidgetTodoConfig: () => invoke<WidgetTodoConfig>("get_desktop_widget_todo_config"),
  setDesktopWidgetTodoConfig: (config: WidgetTodoConfig) =>
    invoke<WidgetTodoConfig>("set_desktop_widget_todo_config", { config }),
  listDesktopWidgetMonitors: () => invoke<WidgetMonitorInfo[]>("list_desktop_widget_monitors"),
  snapDesktopWidgetCorner: (corner: WidgetCorner, monitorIndex?: number) =>
    invoke<void>("snap_desktop_widget_corner", { corner, monitorIndex: monitorIndex ?? null }),
  getDesktopWidgetClickThrough: () => invoke<boolean>("get_desktop_widget_click_through"),
  setDesktopWidgetClickThrough: (enabled: boolean) => invoke<boolean>("set_desktop_widget_click_through", { enabled }),
  openMainWindow: () => invoke<void>("open_main_window"),

  getCanvasFeedStatus: () => invoke<CanvasFeedStatus>("get_canvas_feed_status"),
  saveCanvasFeedUrl: (url: string) => invoke<CanvasFeedStatus>("save_canvas_feed_url", { url }),
  clearCanvasFeedUrl: () => invoke<CanvasFeedStatus>("clear_canvas_feed_url"),
  setCanvasFeedRefreshMinutes: (minutes: number) =>
    invoke<CanvasFeedStatus>("set_canvas_feed_refresh_minutes", { minutes }),
  syncCanvasFeed: () => invoke<CanvasFeedSyncResult>("sync_canvas_feed"),
};
