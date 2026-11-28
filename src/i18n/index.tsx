import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import type { Language, ThemeMode } from "../types";

const en = {
  "app.name": "Course Planner",
  "app.tagline": "Your academic day, in one place",
  "nav.calendar": "Calendar",
  "nav.courses": "Courses",
  "nav.semesters": "Semesters",
  "nav.canvas": "Canvas",
  "nav.settings": "Settings",
  "sidebar.semester": "Current semester",
  "sidebar.noSemester": "No semester yet",
  "sidebar.local": "Local-first workspace",
  "common.add": "Add",
  "common.cancel": "Cancel",
  "common.save": "Save",
  "common.close": "Close",
  "common.retry": "Try again",
  "common.loading": "Loading…",
  "common.error": "Something went wrong",
  "common.comingSoon": "Coming next",
  "calendar.title": "Academic calendar",
  "calendar.subtitle": "A clear view of classes, deadlines and the rest of your day.",
  "calendar.today": "Today",
  "calendar.previous": "Previous",
  "calendar.next": "Next",
  "calendar.day": "Day",
  "calendar.week": "Week",
  "calendar.month": "Month",
  "calendar.agenda": "Agenda",
  "calendar.noClasses": "No classes this week",
  "calendar.noClassesHint": "Create a semester, then add courses or import your SIS timetable.",
  "calendar.createSemester": "Create a semester",
  "calendar.addCourse": "Add a course",
  "calendar.upcomingTitle": "Upcoming",
  "calendar.noUpcoming": "Nothing scheduled yet",
  "calendar.currentTime": "Now",
  "calendar.allDay": "All day",
  "calendar.addEvent": "Add event",
  "calendar.eventHint": "Personal events and deadlines stay in your local academic calendar.",
  "calendar.eventTitle": "Title",
  "calendar.eventType": "Type",
  "calendar.typePersonal": "Personal",
  "calendar.typeCourse": "Course",
  "calendar.typeDeadline": "Deadline",
  "calendar.typeExam": "Exam",
  "calendar.start": "Start",
  "calendar.end": "End",
  "calendar.location": "Location",
  "calendar.description": "Description",
  "calendar.createEvent": "Create event",
  "calendar.creatingEvent": "Creating…",
  "calendar.eventCreated": "Event created",
  "calendar.deleteEvent": "Delete event",
  "calendar.deleteConfirm": "Delete this event from your local calendar?",
  "calendar.toggleComplete": "Toggle completion",
  "calendar.moreEvents": "+{count} more",
  "calendar.monthMobileHint": "Tap a date to open its agenda. Circle intensity reflects occupied hours.",
  "calendar.monthDesktopHint": "Click a date to inspect and edit that day.",
  "calendar.agendaHint": "Chronological list of upcoming events and deadlines.",
  "calendar.monthHint": "A full month at a glance; day intensity reflects scheduled time.",
  "calendar.eventLoadError": "Could not load calendar events.",
  "semesters.title": "Semesters",
  "semesters.subtitle": "Keep every term, including the ones you have finished.",
  "semesters.add": "New semester",
  "semesters.name": "Semester name",
  "semesters.academicYear": "Academic year",
  "semesters.startDate": "Start date",
  "semesters.endDate": "End date",
  "semesters.create": "Create semester",
  "semesters.emptyTitle": "Start with your first semester",
  "semesters.emptyHint": "Semesters own courses, sessions and historical schedules. Nothing is overwritten when you switch terms.",
  "semesters.archived": "Archived",
  "semesters.active": "Active",
  "semesters.created": "Created",
  "semesters.noActive": "No active semester",
  "semesters.dialogTitle": "New semester",
  "semesters.dialogHint": "Dates are stored as calendar dates, not UTC midnight.",
  "semesters.namePlaceholder": "e.g. Fall 2026",
  "semesters.yearPlaceholder": "e.g. 2026–27",
  "semesters.creating": "Creating…",
  "semesters.createdSuccess": "Semester created",
  "courses.title": "Courses",
  "courses.subtitle": "Course details, sections and recurring class sessions.",
  "courses.emptyTitle": "Your course library is empty",
  "courses.emptyHint": "Course creation and SIS text import are the next migration steps.",
  "courses.add": "Add course",
  "courses.importSis": "Import SIS text",
  "courses.importTitle": "Import from SIS text",
  "courses.importHint": "Paste the schedule copied from SIS. Parse first; nothing is saved until you confirm.",
  "courses.pastePlaceholder": "Paste your SIS course schedule here…",
  "courses.parse": "Parse text",
  "courses.parsing": "Parsing…",
  "courses.preview": "Preview",
  "courses.targetSemester": "Target semester",
  "courses.import": "Import courses",
  "courses.importing": "Importing…",
  "courses.imported": "Imported {courses} courses and {sessions} class sessions.",
  "courses.skipped": "{count} duplicate courses skipped.",
  "courses.warnings": "Warnings",
  "courses.noWarnings": "No parser warnings.",
  "courses.sections": "sections",
  "courses.sessionCount": "{count} sessions",
  "courses.credits": "{credits} credits",
  "courses.noSessions": "No valid meeting times",
  "courses.importSuccess": "SIS import complete",
  "courses.loadError": "Could not load courses.",
  "courses.instructor": "Instructor",
  "courses.room": "Room",
  "courses.classNumber": "Class",
  "courses.selectSemester": "Select a semester",
  "courses.addCourse": "Add course",
  "courses.addCourseSoon": "Manual course editing is next",
  "courses.importedBadge": "Imported",
  "courses.schedule": "Schedule",
  "courses.noCourses": "No courses in this semester",
  "courses.noCoursesHint": "Import SIS text or add a course manually.",
  "courses.parsed": "{courses} courses · {sections} sections",
  "courses.unparsed": "Unparsed lines",
  "courses.noSemester": "Create a semester first",
  "canvas.title": "Canvas deadlines",
  "canvas.subtitle": "Assignment and assessment deadlines imported from a Canvas calendar feed.",
  "canvas.importIcs": "Import ICS",
  "canvas.importTitle": "Import Canvas calendar feed",
  "canvas.importHint": "Paste the contents of a Canvas Calendar Feed (.ics). This is a deadline import, not a Canvas course import.",
  "canvas.pastePlaceholder": "Paste the Canvas .ics content here…",
  "canvas.parse": "Parse feed",
  "canvas.parsing": "Parsing…",
  "canvas.preview": "Preview",
  "canvas.import": "Import deadlines",
  "canvas.importing": "Importing…",
  "canvas.imported": "Imported {inserted} new and {updated} updated deadlines.",
  "canvas.warnings": "Warnings",
  "canvas.noWarnings": "No feed warnings.",
  "canvas.noDeadlines": "No Canvas deadlines yet",
  "canvas.noDeadlinesHint": "Paste a Canvas Calendar Feed to import assignment deadlines.",
  "canvas.loadError": "Could not load Canvas deadlines.",
  "canvas.due": "Due",
  "canvas.allDay": "All day",
  "canvas.submitted": "Submitted",
  "canvas.notSubmitted": "Not submitted",
  "canvas.markSubmitted": "Mark submitted",
  "canvas.markNotSubmitted": "Mark not submitted",
  "canvas.cancelled": "Cancelled",
  "canvas.cancelledHint": "Cancelled items are kept locally but hidden by default.",
  "canvas.showCancelled": "Show cancelled",
  "canvas.unknownDue": "No due date",
  "canvas.eventsCount": "{count} deadlines",
  "canvas.parseSummary": "{count} deadlines found",
  "settings.title": "Settings",
  "settings.subtitle": "Appearance, language and the local data boundary.",
  "settings.appearance": "Appearance",
  "settings.appearanceBody": "Choose a light, dark or system-following theme for the whole workspace.",
  "settings.light": "Light",
  "settings.dark": "Dark",
  "settings.system": "Follow system",
  "settings.language": "Language",
  "settings.languageBody": "Change the interface language without changing course or event data.",
  "settings.english": "English",
  "settings.chinese": "简体中文",
  "settings.appInfo": "Application",
  "settings.version": "Version",
  "settings.platform": "Platform",
  "settings.schema": "Database schema",
  "settings.database": "Local database",
  "settings.databaseBody": "Courses, semesters, events and settings are stored in SQLite on this device. No cloud account is required.",
  "settings.privacy": "Privacy boundary",
  "settings.privacyBody": "Microsoft 365 email, AI credentials and raw AI data are Windows-only. Android receives structured schedule data only.",
  "settings.privacyPoint1": "Email bodies and OAuth tokens never leave Windows.",
  "settings.privacyPoint2": "AI-generated activities require explicit confirmation.",
  "settings.about": "About this build",
  "settings.aboutBody": "Tauri 2 + React + TypeScript + Rust. The shared core owns schedule data; platform modules own native capabilities.",
  "dashboard.semesterSnapshot": "Semester snapshot",
  "dashboard.courses": "Courses",
  "dashboard.sessions": "Sessions",
  "dashboard.events": "Events",
  "dashboard.deadlines": "Deadlines",
  "dashboard.localFirst": "Local-first",
  "dashboard.localFirstBody": "Your schedule is available offline. Cross-device sync will stay LAN-only.",
  "dashboard.setup": "Foundation ready",
  "dashboard.setupHint": "SQLite migrations, Rust IPC and the Material 3 shell are connected.",
  "dashboard.quickActions": "Quick actions",
  "dashboard.newSemester": "New semester",
  "dashboard.importSis": "Import SIS text",
  "errors.runtimeTitle": "Connect the Tauri runtime",
  "errors.runtimeHint": "This screen loaded without the Tauri IPC bridge. Run `npm run tauri dev` instead of the browser-only dev server.",
  "errors.dashboardLoad": "Could not load the local workspace.",
  "errors.saveFailed": "Could not save your changes.",
  "status.ready": "Ready",
  "status.empty": "Empty",
} as const;

type MessageKey = keyof typeof en;

const zh: Record<MessageKey, string> = {
  "app.name": "课程规划",
  "app.tagline": "把学术生活收进一个日程",
  "nav.calendar": "日历",
  "nav.courses": "课程",
  "nav.semesters": "学期",
  "nav.canvas": "Canvas",
  "nav.settings": "设置",
  "sidebar.semester": "当前学期",
  "sidebar.noSemester": "尚未创建学期",
  "sidebar.local": "本地优先工作区",
  "common.add": "添加",
  "common.cancel": "取消",
  "common.save": "保存",
  "common.close": "关闭",
  "common.retry": "重试",
  "common.loading": "加载中…",
  "common.error": "出现错误",
  "common.comingSoon": "下一步实现",
  "calendar.title": "学术日历",
  "calendar.subtitle": "课程、截止日期和一天的安排，清楚呈现。",
  "calendar.today": "今天",
  "calendar.previous": "上一周",
  "calendar.next": "下一周",
  "calendar.day": "日",
  "calendar.week": "周",
  "calendar.month": "月",
  "calendar.agenda": "议程",
  "calendar.noClasses": "本周还没有课程",
  "calendar.noClassesHint": "先创建学期，再添加课程或导入 SIS 课表。",
  "calendar.createSemester": "创建学期",
  "calendar.addCourse": "添加课程",
  "calendar.upcomingTitle": "即将开始",
  "calendar.noUpcoming": "暂时没有安排",
  "calendar.currentTime": "现在",
  "calendar.allDay": "全天",
  "calendar.addEvent": "添加事件",
  "calendar.eventHint": "个人事件和截止日期都保存在本地学术日历中。",
  "calendar.eventTitle": "标题",
  "calendar.eventType": "类型",
  "calendar.typePersonal": "个人",
  "calendar.typeCourse": "课程",
  "calendar.typeDeadline": "截止日期",
  "calendar.typeExam": "考试",
  "calendar.start": "开始",
  "calendar.end": "结束",
  "calendar.location": "地点",
  "calendar.description": "描述",
  "calendar.createEvent": "创建事件",
  "calendar.creatingEvent": "创建中…",
  "calendar.eventCreated": "事件已创建",
  "calendar.deleteEvent": "删除事件",
  "calendar.deleteConfirm": "要从本地日历删除这个事件吗？",
  "calendar.toggleComplete": "切换完成状态",
  "calendar.moreEvents": "还有 {count} 项",
  "calendar.monthMobileHint": "点击日期查看当天议程；圆形背景深浅表示占用小时数。",
  "calendar.monthDesktopHint": "点击日期查看和编辑当天安排。",
  "calendar.agendaHint": "按时间顺序查看即将发生的事件和截止日期。",
  "calendar.monthHint": "整月概览；日期背景深浅表示当天安排密度。",
  "calendar.eventLoadError": "无法加载日历事件。",
  "semesters.title": "学期",
  "semesters.subtitle": "保留每一个学期，包括已经结束的学期。",
  "semesters.add": "新建学期",
  "semesters.name": "学期名称",
  "semesters.academicYear": "学年",
  "semesters.startDate": "开始日期",
  "semesters.endDate": "结束日期",
  "semesters.create": "创建学期",
  "semesters.emptyTitle": "从第一个学期开始",
  "semesters.emptyHint": "课程、课节和历史课表都归属于学期。切换学期不会覆盖旧数据。",
  "semesters.archived": "已归档",
  "semesters.active": "当前",
  "semesters.created": "创建于",
  "semesters.noActive": "没有当前学期",
  "semesters.dialogTitle": "新建学期",
  "semesters.dialogHint": "日期按日历日期保存，不会自动变成 UTC 午夜。",
  "semesters.namePlaceholder": "例如：2026 秋季",
  "semesters.yearPlaceholder": "例如：2026–27",
  "semesters.creating": "创建中…",
  "semesters.createdSuccess": "学期已创建",
  "courses.title": "课程",
  "courses.subtitle": "课程详情、教学班和每周重复课节。",
  "courses.emptyTitle": "课程库还是空的",
  "courses.emptyHint": "课程创建和 SIS 文本导入是接下来的迁移步骤。",
  "courses.add": "添加课程",
  "courses.importSis": "导入 SIS 文本",
  "courses.importTitle": "从 SIS 文本导入",
  "courses.importHint": "粘贴从 SIS 复制的课表。先解析预览，确认后才会写入数据库。",
  "courses.pastePlaceholder": "在这里粘贴 SIS 课程表…",
  "courses.parse": "解析文本",
  "courses.parsing": "解析中…",
  "courses.preview": "预览",
  "courses.targetSemester": "目标学期",
  "courses.import": "导入课程",
  "courses.importing": "导入中…",
  "courses.imported": "已导入 {courses} 门课程和 {sessions} 个课节。",
  "courses.skipped": "已跳过 {count} 门重复课程。",
  "courses.warnings": "解析警告",
  "courses.noWarnings": "没有解析警告。",
  "courses.sections": "教学班",
  "courses.sessionCount": "{count} 个课节",
  "courses.credits": "{credits} 学分",
  "courses.noSessions": "没有有效的上课时间",
  "courses.importSuccess": "SIS 导入完成",
  "courses.loadError": "无法加载课程。",
  "courses.instructor": "教师",
  "courses.room": "教室",
  "courses.classNumber": "课号",
  "courses.selectSemester": "选择学期",
  "courses.addCourse": "添加课程",
  "courses.addCourseSoon": "手动编辑课程将在下一步实现",
  "courses.importedBadge": "已导入",
  "courses.schedule": "上课安排",
  "courses.noCourses": "本学期还没有课程",
  "courses.noCoursesHint": "导入 SIS 文本，或手动添加课程。",
  "courses.parsed": "{courses} 门课程 · {sections} 个教学班",
  "courses.unparsed": "未解析的行",
  "courses.noSemester": "请先创建学期",
  "canvas.title": "Canvas 截止日期",
  "canvas.subtitle": "从 Canvas 日历订阅导入的作业和考核截止日期。",
  "canvas.importIcs": "导入 ICS",
  "canvas.importTitle": "导入 Canvas 日历订阅",
  "canvas.importHint": "粘贴 Canvas Calendar Feed（.ics）内容。这里只导入截止日期，不导入 Canvas 课程。",
  "canvas.pastePlaceholder": "在这里粘贴 Canvas .ics 内容…",
  "canvas.parse": "解析订阅",
  "canvas.parsing": "解析中…",
  "canvas.preview": "预览",
  "canvas.import": "导入截止日期",
  "canvas.importing": "导入中…",
  "canvas.imported": "已导入 {inserted} 条新截止日期，更新 {updated} 条。",
  "canvas.warnings": "警告",
  "canvas.noWarnings": "没有订阅警告。",
  "canvas.noDeadlines": "还没有 Canvas 截止日期",
  "canvas.noDeadlinesHint": "粘贴 Canvas 日历订阅即可导入作业截止日期。",
  "canvas.loadError": "无法加载 Canvas 截止日期。",
  "canvas.due": "截止",
  "canvas.allDay": "全天",
  "canvas.submitted": "已提交",
  "canvas.notSubmitted": "未提交",
  "canvas.markSubmitted": "标记为已提交",
  "canvas.markNotSubmitted": "标记为未提交",
  "canvas.cancelled": "已取消",
  "canvas.cancelledHint": "取消的项目仍保留在本地，但默认隐藏。",
  "canvas.showCancelled": "显示已取消",
  "canvas.unknownDue": "没有截止时间",
  "canvas.eventsCount": "{count} 个截止日期",
  "canvas.parseSummary": "找到 {count} 个截止日期",
  "settings.title": "设置",
  "settings.subtitle": "外观、语言和本地数据边界。",
  "settings.appearance": "外观",
  "settings.appearanceBody": "选择浅色、深色或跟随系统的主题，应用于整个工作区。",
  "settings.light": "浅色",
  "settings.dark": "深色",
  "settings.system": "跟随系统",
  "settings.language": "语言",
  "settings.languageBody": "切换界面语言，不会修改课程或事件数据。",
  "settings.english": "English",
  "settings.chinese": "简体中文",
  "settings.appInfo": "应用信息",
  "settings.version": "版本",
  "settings.platform": "平台",
  "settings.schema": "数据库版本",
  "settings.database": "本地数据库",
  "settings.databaseBody": "课程、学期、事件和设置保存在本机 SQLite 中，不要求云端账户。",
  "settings.privacy": "隐私边界",
  "settings.privacyBody": "Microsoft 365 邮件、AI 凭据和原始 AI 数据仅限 Windows。Android 只接收结构化日程数据。",
  "settings.privacyPoint1": "邮件正文和 OAuth 令牌不会离开 Windows。",
  "settings.privacyPoint2": "AI 生成的活动必须经过明确确认。",
  "settings.about": "关于此版本",
  "settings.aboutBody": "Tauri 2 + React + TypeScript + Rust。共享核心负责日程数据，平台模块负责原生能力。",
  "dashboard.semesterSnapshot": "学期概览",
  "dashboard.courses": "课程",
  "dashboard.sessions": "课节",
  "dashboard.events": "事件",
  "dashboard.deadlines": "截止日期",
  "dashboard.localFirst": "本地优先",
  "dashboard.localFirstBody": "日程可离线使用；跨设备同步将只在局域网内进行。",
  "dashboard.setup": "基础架构就绪",
  "dashboard.setupHint": "SQLite 迁移、Rust IPC 和 Material 3 外壳已经连通。",
  "dashboard.quickActions": "快捷操作",
  "dashboard.newSemester": "新建学期",
  "dashboard.importSis": "导入 SIS 文本",
  "errors.runtimeTitle": "需要连接 Tauri 运行时",
  "errors.runtimeHint": "此页面没有检测到 Tauri IPC 桥接。请使用 `npm run tauri dev`，不要只启动浏览器开发服务器。",
  "errors.dashboardLoad": "无法加载本地工作区。",
  "errors.saveFailed": "无法保存更改。",
  "status.ready": "就绪",
  "status.empty": "空",
};

const messages: Record<Language, Record<MessageKey, string>> = { en, zh };

interface PreferencesContextValue {
  language: Language;
  themeMode: ThemeMode;
  resolvedTheme: "light" | "dark";
  setLanguage: (language: Language) => void;
  setThemeMode: (mode: ThemeMode) => void;
  t: (key: MessageKey, vars?: Record<string, string | number>) => string;
}

const PreferencesContext = createContext<PreferencesContextValue | null>(null);

function readThemeMode(): ThemeMode {
  if (typeof window === "undefined") return "system";
  const saved = window.localStorage.getItem("cp.theme");
  return saved === "light" || saved === "dark" || saved === "system" ? saved : "system";
}

function readLanguage(): Language {
  if (typeof window === "undefined") return "zh";
  const saved = window.localStorage.getItem("cp.language");
  return saved === "en" ? "en" : "zh";
}

function systemTheme(): "light" | "dark" {
  if (typeof window === "undefined") return "light";
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

export function PreferencesProvider({ children }: { children: ReactNode }) {
  const [themeMode, setThemeModeState] = useState<ThemeMode>(readThemeMode);
  const [language, setLanguageState] = useState<Language>(readLanguage);
  const [resolvedTheme, setResolvedTheme] = useState<"light" | "dark">(() =>
    themeMode === "system" ? systemTheme() : themeMode,
  );

  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const update = () => {
      setResolvedTheme(themeMode === "system" ? (media.matches ? "dark" : "light") : themeMode);
    };
    update();
    if (themeMode === "system") {
      media.addEventListener("change", update);
      return () => media.removeEventListener("change", update);
    }
    return undefined;
  }, [themeMode]);

  useEffect(() => {
    document.documentElement.dataset.theme = resolvedTheme;
    document.documentElement.lang = language === "zh" ? "zh-CN" : "en";
  }, [resolvedTheme, language]);

  const setThemeMode = useCallback((mode: ThemeMode) => {
    setThemeModeState(mode);
    window.localStorage.setItem("cp.theme", mode);
  }, []);

  const setLanguage = useCallback((next: Language) => {
    setLanguageState(next);
    window.localStorage.setItem("cp.language", next);
  }, []);

  const t = useCallback(
    (key: MessageKey, vars?: Record<string, string | number>) => {
      let message = messages[language][key] ?? key;
      if (vars) {
        for (const [name, value] of Object.entries(vars)) {
          message = message.split(`{${name}}`).join(String(value));
        }
      }
      return message;
    },
    [language],
  );

  const value = useMemo(
    () => ({
      language,
      themeMode,
      resolvedTheme,
      setLanguage,
      setThemeMode,
      t,
    }),
    [language, themeMode, resolvedTheme, setLanguage, setThemeMode, t],
  );

  return <PreferencesContext.Provider value={value}>{children}</PreferencesContext.Provider>;
}

export function usePreferences(): PreferencesContextValue {
  const value = useContext(PreferencesContext);
  if (!value) throw new Error("usePreferences must be used inside PreferencesProvider");
  return value;
}

export type { MessageKey };
