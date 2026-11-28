export type Language = "zh" | "en";
export type ThemeMode = "light" | "dark" | "system";
export type PageId = "calendar" | "courses" | "semesters" | "settings";

export interface Semester {
  id: string;
  name: string;
  academicYear: string;
  startDate: string;
  endDate: string;
  isArchived: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface CalendarEvent {
  id: string;
  title: string;
  startAt: string;
  endAt: string;
  allDay: boolean;
  eventType: string;
  completed: boolean;
  location?: string | null;
}

export interface EntityCounts {
  semesters: number;
  courses: number;
  classSessions: number;
  events: number;
  deadlines: number;
}

export interface DashboardState {
  schemaVersion: number;
  counts: EntityCounts;
  semesters: Semester[];
  upcomingEvents: CalendarEvent[];
  activeSemesterId?: string | null;
}

export interface CreateSemesterInput {
  name: string;
  academicYear: string;
  startDate: string;
  endDate: string;
}

export interface AppInfo {
  name: string;
  version: string;
  platform: string;
  schemaVersion: number;
}
