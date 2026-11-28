import { invoke } from "@tauri-apps/api/core";
import type {
  AppInfo,
  CalendarEvent,
  Course,
  CreateEventInput,
  CreateSemesterInput,
  DashboardState,
  ImportSummary,
  Semester,
  SisCourse,
  SisParseResult,
} from "../types";

export const api = {
  getDashboard: () => invoke<DashboardState>("get_dashboard"),
  listSemesters: () => invoke<Semester[]>("list_semesters"),
  createSemester: (input: CreateSemesterInput) =>
    invoke<Semester>("create_semester", { input }),
  getAppInfo: () => invoke<AppInfo>("app_info"),
  parseSisText: (text: string) =>
    invoke<SisParseResult>("parse_sis_text_command", { text }),
  listCourses: (semesterId: string) =>
    invoke<Course[]>("list_courses", { semesterId }),
  importSisCourses: (semesterId: string, courses: SisCourse[]) =>
    invoke<ImportSummary>("import_sis_courses", {
      input: { semesterId, courses },
    }),
  listEvents: (semesterId?: string | null) =>
    invoke<CalendarEvent[]>("list_events", { semesterId: semesterId ?? null }),
  createEvent: (input: CreateEventInput) =>
    invoke<CalendarEvent>("create_event", { input }),
  setEventCompleted: (eventId: string, completed: boolean) =>
    invoke<void>("set_event_completed", { eventId, completed }),
  deleteEvent: (eventId: string) =>
    invoke<void>("delete_event", { eventId }),
};

export function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "string") return error;
  return "Unknown error";
}
