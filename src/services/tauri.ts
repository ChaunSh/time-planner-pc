import { invoke } from "@tauri-apps/api/core";
import type {
  AppInfo,
  CreateSemesterInput,
  DashboardState,
  Semester,
} from "../types";

export const api = {
  getDashboard: () => invoke<DashboardState>("get_dashboard"),
  listSemesters: () => invoke<Semester[]>("list_semesters"),
  createSemester: (input: CreateSemesterInput) =>
    invoke<Semester>("create_semester", { input }),
  getAppInfo: () => invoke<AppInfo>("app_info"),
};

export function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "string") return error;
  return "Unknown error";
}
