import { invoke } from "@tauri-apps/api/core";
import type {
  AppInfo,
  Course,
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
};

export function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "string") return error;
  return "Unknown error";
}
