export type Language = "zh" | "en";
export type ThemeMode = "light" | "dark" | "system";
export type AccentColor =
  | "dynamic"
  | "indigo"
  | "ocean"
  | "teal"
  | "emerald"
  | "amber"
  | "coral"
  | "rose"
  | "plum";
export type PageId = "calendar" | "courses" | "activities" | "canvas" | "ai" | "settings";
export type RepeatPattern = "none" | "weekly" | "odd" | "even";

export interface DynamicColorScheme {
  primary: string;
  onPrimary: string;
  primaryContainer: string;
  onPrimaryContainer: string;
  secondary: string;
  onSecondary: string;
  secondaryContainer: string;
  onSecondaryContainer: string;
  tertiary: string;
  onTertiary: string;
  tertiaryContainer: string;
  onTertiaryContainer: string;
  surface: string;
  surfaceDim: string;
  surfaceBright: string;
  surfaceContainerLowest: string;
  surfaceContainerLow: string;
  surfaceContainer: string;
  surfaceContainerHigh: string;
  surfaceContainerHighest: string;
  onSurface: string;
  onSurfaceVariant: string;
  outline: string;
  outlineVariant: string;
  inverseSurface: string;
  inverseOnSurface: string;
}

export interface DynamicPalette {
  available: boolean;
  source: "material_you" | "wallpaper";
  light: DynamicColorScheme;
  dark: DynamicColorScheme;
}

export interface AndroidWidgetConfig extends WidgetTodoConfig {
  compact: boolean;
}

export interface AndroidWidgetStatus {
  count: number;
  canPin: boolean;
}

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

export type CalendarEventSource = "local" | "canvas" | "course" | "academic";

export interface CalendarEvent {
  id: string;
  title: string;
  startAt: string;
  endAt: string;
  allDay: boolean;
  eventType: string;
  completed: boolean;
  location?: string | null;
  description?: string | null;
  url?: string | null;
  source?: CalendarEventSource;
  canvasDeadlineId?: string | null;
  courseId?: string | null;
  courseSessionId?: string | null;
  scheduleExceptionId?: string | null;
  repeatPattern?: RepeatPattern | null;
  repeatUntil?: string | null;
  parentEventId?: string | null;
}

export interface CreateEventInput {
  semesterId?: string | null;
  title: string;
  description?: string | null;
  location?: string | null;
  startAt: string;
  endAt: string;
  allDay: boolean;
  eventType: string;
  repeatPattern?: RepeatPattern | null;
  repeatUntil?: string | null;
  courseId?: string | null;
}

export interface UpdateEventInput extends CreateEventInput {
  id: string;
}

export type ScheduleExceptionType = "cancelled" | "moved" | "makeup";

export interface ScheduleException {
  id: string;
  classSessionId: string;
  courseId: string;
  originalDate: string;
  exceptionType: ScheduleExceptionType;
  newDate?: string | null;
  newStartTime?: string | null;
  newEndTime?: string | null;
  newClassroom?: string | null;
  note?: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface CreateScheduleExceptionInput {
  classSessionId: string;
  originalDate: string;
  exceptionType: ScheduleExceptionType;
  newDate?: string | null;
  newStartTime?: string | null;
  newEndTime?: string | null;
  newClassroom?: string | null;
  note?: string | null;
}

export type SemesterDateKind = "holiday" | "special_teaching" | "exam" | "academic";

export interface SemesterDate {
  id: string;
  semesterId: string;
  kind: SemesterDateKind;
  startDate: string;
  endDate: string;
  title: string;
  notes?: string | null;
  teachingWeek?: number | null;
  weekday?: number | null;
  createdAt: string;
  updatedAt: string;
}

export interface CreateSemesterDateInput {
  semesterId: string;
  kind: SemesterDateKind;
  startDate: string;
  endDate: string;
  title: string;
  notes?: string | null;
}

export interface DeviceIdentity {
  id: string;
  name: string;
}

export interface LanServerInfo {
  deviceId: string;
  deviceName: string;
  port: number;
  addresses: string[];
  fingerprint: string;
  pairingCode: string;
  expiresAt: string;
}

export interface LanPeer {
  id: string;
  name: string;
  fingerprint: string;
  address?: string | null;
  port?: number | null;
  pairedAt: string;
  lastSyncedAt?: string | null;
}

export interface LanDiscovery {
  deviceId: string;
  deviceName: string;
  address: string;
  port: number;
  fingerprint: string;
}

export interface PairLanInput {
  address: string;
  port: number;
  code: string;
  fingerprint: string;
}

export interface LanSyncResult {
  peerId: string;
  syncedAt: string;
  summary: {
    inserted: number;
    updated: number;
    skipped: number;
    deleted: number;
    conflicts: string[];
  };
  remoteSummary: {
    inserted: number;
    updated: number;
    skipped: number;
    deleted: number;
    conflicts: string[];
  };
}

export interface MailServiceStatus {
  running: boolean;
  health?: {
    status: string;
    protocolVersion: number;
    serviceVersion: string;
    pipeName: string;
  };
  error?: string;
}

export interface MailConfig {
  clientId: string;
  tenant: string;
  redirectUri: string;
  emailRetentionDays: number;
  rawAiRetentionDays: number;
  automaticCleanup: boolean;
  syncIntervalMinutes: number;
}

export interface MailSyncStatus {
  intervalMinutes: number;
  lastSyncAt?: string | null;
  nextSyncAt?: string | null;
  inProgress: boolean;
  configured: boolean;
}

export interface MailAuthStatus {
  configured: boolean;
  authenticated: boolean;
  account?: string | null;
  inProgress?: boolean;
  userCode?: string | null;
  verificationUrl?: string | null;
  expiresAt?: string | null;
  message: string;
}

export interface MailSyncResult {
  mailbox: string;
  total: number;
  fetched: number;
  messages: Array<{
    uid: string;
    subject: string;
    from: string;
    date?: string | null;
  }>;
  message: string;
}

export interface MailRetention {
  emailRetentionDays: number;
  rawAiRetentionDays: number;
  automaticCleanup: boolean;
  lastCleanupAt?: string | null;
  nextCleanupAt?: string | null;
}

export interface MailCacheStats {
  cachedEmails: number;
  lastSyncAt?: string | null;
  lastCleanupAt?: string | null;
  nextCleanupAt?: string | null;
}

export interface AiConfig {
  baseUrl: string;
  model: string;
  hasApiKey: boolean;
  classificationRules: string;
  temperature: number;
  timeoutSeconds: number;
  maxRetries: number;
  autoClassifyEmail: boolean;
  filePurpose: string;
  multimodalModel: boolean;
}

export interface SetAiConfigInput {
  baseUrl: string;
  model: string;
  apiKey?: string | null;
  classificationRules?: string;
  temperature?: number;
  timeoutSeconds?: number;
  maxRetries?: number;
  autoClassifyEmail?: boolean;
  filePurpose?: string;
  multimodalModel?: boolean;
}

export interface ActivitySuggestion {
  id: string;
  sourceKind: string;
  sourceRef?: string | null;
  title: string;
  description?: string | null;
  location?: string | null;
  startAt: string;
  endAt: string;
  confidence: number;
  status: string;
  createdAt: string;
  reviewedAt?: string | null;
  eventId?: string | null;
  bilingualJson?: string | null;
}

export interface AnalyzeTextInput {
  text: string;
  sourceRef?: string | null;
}

export interface AiAnalysisResult {
  runId: string;
  suggestions: ActivitySuggestion[];
  classification: AiClassification;
  cached?: boolean;
}

export interface AiClassification {
  id: string;
  sourceKind: "text" | "email";
  sourceRef?: string | null;
  importance: "high" | "medium" | "low";
  reasonZh: string;
  reasonEn: string;
  createdAt: string;
}

export interface SyncedAiResult {
  id: string; kind: "activity" | "classification";
  titleZh: string; titleEn: string; descriptionZh: string; descriptionEn: string;
  locationZh: string; locationEn: string; importance: "high" | "medium" | "low";
  status: "pending" | "accepted" | "rejected" | "classified";
  startAt: string | null; endAt: string | null; updatedAt: string;
}

export interface AiRun {
  id: string;
  provider: string;
  model: string;
  purpose: string;
  promptSha256: string;
  responseSha256?: string | null;
  status: string;
  errorCode?: string | null;
  createdAt: string;
}

export interface CachedMailSummary {
  uid: string;
  folder: string;
  subject: string;
  from: string;
  receivedAt?: string | null;
  hasBody: boolean;
  fetchStatus?: string | null;
}

export interface AiCleanupSummary {
  deletedSuggestions: number;
  deletedRuns: number;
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

export interface UpdateSemesterInput extends CreateSemesterInput {
  id: string;
}

export interface AppInfo {
  name: string;
  version: string;
  platform: string;
  schemaVersion: number;
}

export interface ClassSession {
  id: string;
  courseId: string;
  weekday: number;
  startTime: string;
  endTime: string;
  classroom?: string | null;
  firstDate?: string | null;
  lastDate?: string | null;
  teachingWeeks: string;
}

export interface Course {
  id: string;
  semesterId: string;
  code?: string | null;
  name: string;
  section?: string | null;
  component?: string | null;
  credits?: number | null;
  gradingBasis?: string | null;
  instructor?: string | null;
  color?: string | null;
  notes?: string | null;
  sessions: ClassSession[];
}

export interface CourseSessionInput {
  id?: string | null;
  weekday: number;
  startTime: string;
  endTime: string;
  classroom?: string | null;
  firstDate?: string | null;
  lastDate?: string | null;
  teachingWeeks?: string | null;
}

export interface CourseWriteInput {
  code?: string | null;
  name: string;
  section?: string | null;
  component?: string | null;
  credits?: number | null;
  gradingBasis?: string | null;
  instructor?: string | null;
  color?: string | null;
  notes?: string | null;
  sessions: CourseSessionInput[];
}

export interface CreateCourseInput extends CourseWriteInput {
  semesterId: string;
}

export interface UpdateCourseInput extends CourseWriteInput {
  id: string;
}

export interface SisWarning {
  kind: string;
  message: string;
  courseCode?: string | null;
  line?: number | null;
}

export interface SisClassSection {
  classNumber?: string | null;
  section?: string | null;
  component?: string | null;
  days: string[];
  startTime?: string | null;
  endTime?: string | null;
  room?: string | null;
  instructors: string[];
  startDate?: string | null;
  endDate?: string | null;
}

export interface SisCourse {
  code: string;
  name: string;
  enrollmentStatus: string;
  units?: string | null;
  gradingBasis?: string | null;
  sections: SisClassSection[];
  unparsedLines: string[];
}

export interface SisParseResult {
  courses: SisCourse[];
  warnings: SisWarning[];
}

export interface ImportSummary {
  importedCourses: number;
  importedSessions: number;
  skippedCourses: number;
  warnings: string[];
}

export type WidgetTodoMode = "auto" | "manual" | "hybrid";
export type WidgetLayer = "desktop" | "normal" | "top";
export type WidgetCorner = "top-left" | "top-right" | "bottom-left" | "bottom-right";

export interface WidgetOptions {
  alwaysOnTop: boolean;
  layer: WidgetLayer;
  locked: boolean;
  compact: boolean;
  autoHideFullscreen: boolean;
}

export interface WidgetMonitorInfo {
  index: number;
  name: string;
  width: number;
  height: number;
  scaleFactor: number;
  isPrimary: boolean;
  isCurrent: boolean;
}

export interface WidgetTodoConfig {
  mode: WidgetTodoMode;
  autoDays: number;
  pinnedIds: string[];
  syncContent: boolean;
}

export interface CreateTodoInput {
  title: string;
  courseName?: string | null;
  dueAt?: string | null;
  plannedAt?: string | null;
  description?: string | null;
}

export interface CanvasDeadline {
  id: string;
  canvasUid: string;
  title: string;
  courseName?: string | null;
  dueAt?: string | null;
  description?: string | null;
  submissionStatus: "not_submitted" | "submitted";
  allDay: boolean;
  cancelled: boolean;
  timezone?: string | null;
  dueOverrideAt?: string | null;
  plannedAt?: string | null;
  lastSyncedAt: string;
  removed?: boolean;
  autoCompleted?: boolean;
  isManual?: boolean;
  url?: string | null;
}

export interface CanvasIcsEvent {
  uid: string;
  title: string;
  courseName?: string | null;
  dueAt?: string | null;
  description?: string | null;
  url?: string | null;
  allDay: boolean;
  timezone?: string | null;
  cancelled: boolean;
}

export interface CanvasWarning {
  kind: string;
  message: string;
  uid?: string | null;
}

export interface CanvasParseResult {
  events: CanvasIcsEvent[];
  warnings: CanvasWarning[];
}

export interface CanvasImportSummary {
  inserted: number;
  updated: number;
  cancelled: number;
  warnings: string[];
}

export interface CanvasFeedStatus {
  configured: boolean;
  host?: string | null;
  lastSyncedAt?: string | null;
  autoRefreshMinutes: number;
  secureStorageAvailable: boolean;
}

export interface CanvasFeedSyncResult {
  summary: CanvasImportSummary;
  syncedAt: string;
}

export interface ReminderSettings {
  enabled: boolean;
  leadMinutes: number[];
  keepAliveService: boolean;
}

export interface ReminderEvent {
  id: string;
  title: string;
  startMillis: number;
  location: string;
  eventType: string;
}

export interface LanPairingQrPayload {
  v: 1;
  a: string[];
  p: number;
  c: string;
  f: string;
  n?: string;
}

