import { invoke } from "@tauri-apps/api/core";
import type {
  AppInfo,
  CalendarEvent,
  CanvasDeadline,
  CanvasImportSummary,
  CanvasParseResult,
  Course,
  CreateCourseInput,
  CreateEventInput,
  CreateScheduleExceptionInput,
  CreateSemesterDateInput,
  CreateSemesterInput,
  CreateTodoInput,
  DashboardState,
  DeviceIdentity,
  ImportSummary,
  LanDiscovery,
  LanPeer,
  LanServerInfo,
  LanSyncResult,
  PairLanInput,
  ReminderEvent,
  ReminderSettings,
  ScheduleException,
  Semester,
  SemesterDate,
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
  androidLanAutoStatus: () => invoke<{ enabled: boolean; lastAttempt: string; lastResult: string }>("android_lan_auto_status"),
  setAndroidLanAutoSync: (enabled: boolean) => invoke<void>("set_android_lan_auto_sync", { enabled }),
  listSyncConflicts: () => invoke<string[]>("list_sync_conflicts"),
  clearSyncConflicts: (acknowledged: string[]) => invoke<string[]>("clear_sync_conflicts", { acknowledged }),
  startLanServer: () => invoke<LanServerInfo>("start_lan_server"),
  stopLanServer: () => invoke<void>("stop_lan_server"),
  lanServerStatus: () => invoke<LanServerInfo | null>("lan_server_status"),
  refreshLanPairingCode: () => invoke<LanServerInfo>("refresh_lan_pairing_code"),
  discoverLanPeers: (timeoutMs = 2500) =>
    invoke<LanDiscovery[]>("discover_lan_peers", { timeoutMs }),
  pairLanDevice: (input: PairLanInput) =>
    invoke<LanPeer>("pair_lan_device", { input }),
  syncLanPeer: (peerId: string) =>
    invoke<LanSyncResult>("sync_lan_peer", { peerId }),
  removeLanPeer: (peerId: string) =>
    invoke<void>("remove_lan_peer", { peerId }),
  takeAndroidWidgetDestination: () => invoke<number | null>("take_android_widget_destination"),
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
  setCanvasDeadlineTimes: (deadlineId: string, dueOverrideAt: string | null, plannedAt: string | null) =>
    invoke<void>("set_canvas_deadline_times", { deadlineId, dueOverrideAt, plannedAt }),
  createTodoItem: (input: CreateTodoInput) =>
    invoke<CanvasDeadline>("create_todo_item", { input }),
  setTodoRemoved: (deadlineId: string, removed: boolean) =>
    invoke<void>("set_todo_removed", { deadlineId, removed }),
  deleteTodoPermanently: (deadlineId: string) =>
    invoke<void>("delete_todo_permanently", { deadlineId }),
  getCanvasAutoComplete: () => invoke<boolean>("get_canvas_auto_complete"),
  setCanvasAutoComplete: (enabled: boolean) =>
    invoke<number>("set_canvas_auto_complete", { enabled }),
  getReminderSettings: () => invoke<ReminderSettings>("get_reminder_settings"),
  setReminderSettings: (settings: ReminderSettings) =>
    invoke<ReminderSettings>("set_reminder_settings", { settings }),
  syncReminderSchedule: (events: ReminderEvent[], language: "zh" | "en") =>
    invoke<void>("sync_reminder_schedule", { events, language }),
  sendTestNotification: (language: "zh" | "en") =>
    invoke<boolean>("send_test_notification", { language }),
  notificationPermissionStatus: () => invoke<boolean>("notification_permission_status"),
  requestNotificationPermission: () => invoke<boolean>("request_notification_permission"),
};

export function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "string") return error;
  return "Unknown error";
}
