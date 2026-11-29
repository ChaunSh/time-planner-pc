import { invoke } from "@tauri-apps/api/core";
import type {
  AppInfo,
  CalendarEvent,
  CanvasDeadline,
  CanvasFeedStatus,
  CanvasFeedSyncResult,
  ActivitySuggestion,
  AiAnalysisResult,
  AiCleanupSummary,
  AiConfig,
  AiRun,
  AnalyzeTextInput,
  CachedMailSummary,
  CanvasImportSummary,
  CanvasParseResult,
  Course,
  CreateCourseInput,
  CreateEventInput,
  CreateScheduleExceptionInput,
  CreateSemesterDateInput,
  CreateSemesterInput,
  DashboardState,
  DeviceIdentity,
  ImportSummary,
  LanDiscovery,
  LanPeer,
  LanServerInfo,
  LanSyncResult,
  MailServiceStatus,
  PairLanInput,
  ScheduleException,
  Semester,
  SemesterDate,
  SetAiConfigInput,
  SisCourse,
  SisParseResult,
  UpdateCourseInput,
  UpdateEventInput,
  UpdateSemesterInput,
} from "../types";

export const api = {
  getDashboard: () => invoke<DashboardState>("get_dashboard"),
  listSemesters: () => invoke<Semester[]>("list_semesters"),
  createSemester: (input: CreateSemesterInput) =>
    invoke<Semester>("create_semester", { input }),
  updateSemester: (input: UpdateSemesterInput) =>
    invoke<Semester>("update_semester", { input }),
  setActiveSemester: (semesterId: string | null) =>
    invoke<void>("set_active_semester", { semesterId }),
  setSemesterArchived: (semesterId: string, archived: boolean) =>
    invoke<void>("set_semester_archived", { semesterId, archived }),
  deleteSemester: (semesterId: string) =>
    invoke<void>("delete_semester", { semesterId }),
  getAppInfo: () => invoke<AppInfo>("app_info"),
  parseSisText: (text: string) =>
    invoke<SisParseResult>("parse_sis_text_command", { text }),
  listCourses: (semesterId: string) =>
    invoke<Course[]>("list_courses", { semesterId }),
  createCourse: (input: CreateCourseInput) =>
    invoke<Course>("create_course", { input }),
  updateCourse: (input: UpdateCourseInput) =>
    invoke<Course>("update_course", { input }),
  deleteCourse: (courseId: string) =>
    invoke<void>("delete_course", { courseId }),
  listScheduleExceptions: (semesterId?: string | null) =>
    invoke<ScheduleException[]>("list_schedule_exceptions", {
      semesterId: semesterId ?? null,
    }),
  createScheduleException: (input: CreateScheduleExceptionInput) =>
    invoke<ScheduleException>("create_schedule_exception", { input }),
  deleteScheduleException: (exceptionId: string) =>
    invoke<void>("delete_schedule_exception", { exceptionId }),
  listSemesterDates: (semesterId: string) =>
    invoke<SemesterDate[]>("list_semester_dates", { semesterId }),
  createSemesterDate: (input: CreateSemesterDateInput) =>
    invoke<SemesterDate>("create_semester_date", { input }),
  deleteSemesterDate: (dateId: string) =>
    invoke<void>("delete_semester_date", { dateId }),
  deviceIdentity: () => invoke<DeviceIdentity>("device_identity"),
  setDeviceName: (name: string) =>
    invoke<DeviceIdentity>("set_device_name", { name }),
  listLanPeers: () => invoke<LanPeer[]>("list_lan_peers"),
  startLanServer: () => invoke<LanServerInfo>("start_lan_server"),
  stopLanServer: () => invoke<void>("stop_lan_server"),
  lanServerStatus: () => invoke<LanServerInfo | null>("lan_server_status"),
  discoverLanPeers: (timeoutMs = 2500) =>
    invoke<LanDiscovery[]>("discover_lan_peers", { timeoutMs }),
  pairLanDevice: (input: PairLanInput) =>
    invoke<LanPeer>("pair_lan_device", { input }),
  syncLanPeer: (peerId: string) =>
    invoke<LanSyncResult>("sync_lan_peer", { peerId }),
  removeLanPeer: (peerId: string) =>
    invoke<void>("remove_lan_peer", { peerId }),
  startMailService: () => invoke<Record<string, unknown>>("start_mail_service"),
  stopMailService: () => invoke<Record<string, unknown>>("stop_mail_service"),
  mailServiceStatus: () => invoke<MailServiceStatus>("mail_service_status"),
  mailServiceCall: <T>(method: string, params: Record<string, unknown> = {}) =>
    invoke<T>("mail_service_call", { method, params }),
  getAiConfig: () => invoke<AiConfig>("get_ai_config"),
  setAiConfig: (input: SetAiConfigInput) =>
    invoke<AiConfig>("set_ai_config", { input }),
  analyzeText: (input: AnalyzeTextInput) =>
    invoke<AiAnalysisResult>("analyze_text", { input }),
  listActivitySuggestions: (status?: string) =>
    invoke<ActivitySuggestion[]>("list_activity_suggestions", { status }),
  acceptActivitySuggestion: (suggestionId: string) =>
    invoke<ActivitySuggestion>("accept_activity_suggestion", { suggestionId }),
  rejectActivitySuggestion: (suggestionId: string) =>
    invoke<ActivitySuggestion>("reject_activity_suggestion", { suggestionId }),
  listAiRuns: (limit = 20) => invoke<AiRun[]>("list_ai_runs", { limit }),
  cleanupAiData: (retentionDays: number) =>
    invoke<AiCleanupSummary>("cleanup_ai_data", { retentionDays }),
  listCachedMail: () =>
    invoke<{ emails: CachedMailSummary[] }>("list_cached_mail"),
  analyzeCachedEmail: (uid: string) =>
    invoke<AiAnalysisResult>("analyze_cached_email", { uid }),
  showDesktopWidget: () => invoke<boolean>("show_desktop_widget"),
  hideDesktopWidget: () => invoke<boolean>("hide_desktop_widget"),
  toggleDesktopWidget: () => invoke<boolean>("toggle_desktop_widget"),
  desktopWidgetVisible: () => invoke<boolean>("desktop_widget_visible"),
  openMainWindow: () => invoke<void>("open_main_window"),
  writeAndroidWidgetSnapshot: (snapshot: Record<string, unknown>) =>
    invoke<void>("write_android_widget_snapshot", { snapshot }),
  importSisCourses: (semesterId: string, courses: SisCourse[]) =>
    invoke<ImportSummary>("import_sis_courses", {
      input: { semesterId, courses },
    }),
  listEvents: (semesterId?: string | null) =>
    invoke<CalendarEvent[]>("list_events", { semesterId: semesterId ?? null }),
  createEvent: (input: CreateEventInput) =>
    invoke<CalendarEvent>("create_event", { input }),
  updateEvent: (input: UpdateEventInput) =>
    invoke<CalendarEvent>("update_event", { input }),
  setEventCompleted: (eventId: string, completed: boolean) =>
    invoke<void>("set_event_completed", { eventId, completed }),
  deleteEvent: (eventId: string) =>
    invoke<void>("delete_event", { eventId }),
  parseCanvasIcs: (text: string) =>
    invoke<CanvasParseResult>("parse_canvas_ics_command", { text }),
  importCanvasIcs: (text: string) =>
    invoke<CanvasImportSummary>("import_canvas_ics", { text }),
  listCanvasDeadlines: (includeCancelled = false) =>
    invoke<CanvasDeadline[]>("list_canvas_deadlines", { includeCancelled }),
  setCanvasSubmission: (deadlineId: string, submitted: boolean) =>
    invoke<void>("set_canvas_submission", { deadlineId, submitted }),
  getCanvasFeedStatus: () => invoke<CanvasFeedStatus>("get_canvas_feed_status"),
  saveCanvasFeedUrl: (url: string) =>
    invoke<CanvasFeedStatus>("save_canvas_feed_url", { url }),
  clearCanvasFeedUrl: () => invoke<CanvasFeedStatus>("clear_canvas_feed_url"),
  setCanvasFeedRefreshMinutes: (minutes: number) =>
    invoke<CanvasFeedStatus>("set_canvas_feed_refresh_minutes", { minutes }),
  syncCanvasFeed: () => invoke<CanvasFeedSyncResult>("sync_canvas_feed"),
};

export function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "string") return error;
  return "Unknown error";
}
