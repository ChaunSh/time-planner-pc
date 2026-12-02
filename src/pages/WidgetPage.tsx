import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import "../styles/widget.css";
import { Icon, type IconName } from "../components/Icon";
import { expandRecurringEvents } from "../calendar/activities";
import { courseSessionsToCalendarEvents } from "../calendar/courses";
import { semesterDatesToCalendarEvents } from "../calendar/semesterDates";
import {
  formatDateTimeShort,
  formatMonthDayTime,
  formatMonthDayWeekday,
  formatTime,
  isSameDay,
  parseEventDate,
  resolveActiveSemester,
} from "../calendar/date";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import { winApi } from "../services/windowsApi";
import type {
  CalendarEvent,
  CanvasDeadline,
  WidgetCorner,
  WidgetLayer,
  WidgetMonitorInfo,
  WidgetOptions,
  WidgetTodoConfig,
} from "../types";

interface WidgetItem {
  id: string;
  title: string;
  start: Date;
  end: Date;
  location?: string | null;
  allDay: boolean;
}

interface SerializedWidgetItem {
  id: string;
  title: string;
  start: string;
  end: string;
  location?: string | null;
  allDay: boolean;
}

interface WidgetSnapshot {
  semesterName: string | null;
  items: SerializedWidgetItem[];
  deadlines: CanvasDeadline[];
}

const LAYER_CYCLE: readonly WidgetLayer[] = ["desktop", "normal", "top"];

function nextLayer(current: WidgetLayer): WidgetLayer {
  const idx = LAYER_CYCLE.indexOf(current);
  return LAYER_CYCLE[(idx + 1) % LAYER_CYCLE.length];
}

const SNAPSHOT_KEY = "cp.widget.snapshot.v1";
const DAY_MS = 86_400_000;

function startOfDay(date: Date): Date {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate());
}

function parseEvent(event: CalendarEvent): WidgetItem | null {
  const start = parseEventDate(event.startAt);
  const rawEnd = parseEventDate(event.endAt);
  if (Number.isNaN(start.getTime()) || Number.isNaN(rawEnd.getTime())) return null;
  const end = event.allDay ? new Date(rawEnd.getTime() + DAY_MS - 1) : rawEnd;
  return {
    id: event.id,
    title: event.title,
    start,
    end,
    location: event.location,
    allDay: event.allDay,
  };
}

function effectiveDue(item: CanvasDeadline): string | null {
  return item.dueOverrideAt ?? item.dueAt ?? null;
}

function displayDeadlineTime(item: CanvasDeadline): string | null {
  return item.plannedAt ?? item.dueOverrideAt ?? item.dueAt ?? null;
}

function parseDeadlineMs(item: CanvasDeadline, value: string | null): number | null {
  if (!value) return null;
  const raw =
    item.allDay && !item.plannedAt && !item.dueOverrideAt && /^\d{4}-\d{2}-\d{2}$/.test(value)
      ? `${value}T23:59:59`
      : value;
  const ms = new Date(raw).getTime();
  return Number.isNaN(ms) ? null : ms;
}

function readStoredSnapshot(): { semesterName: string | null; items: WidgetItem[]; deadlines: CanvasDeadline[] } | null {
  try {
    const raw = localStorage.getItem(SNAPSHOT_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as WidgetSnapshot;
    const items: WidgetItem[] = (parsed.items ?? [])
      .map((item) => ({
        ...item,
        start: new Date(item.start),
        end: new Date(item.end),
      }))
      .filter((item) => !Number.isNaN(item.start.getTime()) && !Number.isNaN(item.end.getTime()));
    return {
      semesterName: parsed.semesterName ?? null,
      items,
      deadlines: Array.isArray(parsed.deadlines) ? parsed.deadlines : [],
    };
  } catch {
    return null;
  }
}

function writeStoredSnapshot(semesterName: string | null, items: WidgetItem[], deadlines: CanvasDeadline[]) {
  try {
    const payload: WidgetSnapshot = {
      semesterName,
      items: items.map((item) => ({
        ...item,
        start: item.start.toISOString(),
        end: item.end.toISOString(),
      })),
      deadlines,
    };
    localStorage.setItem(SNAPSHOT_KEY, JSON.stringify(payload));
  } catch {
    // Ignore storage quota errors in widget snapshot cache.
  }
}

export function WidgetPage() {
  const { language, t } = usePreferences();
  const locale = language === "zh" ? "zh-CN" : "en-US";
  const [items, setItems] = useState<WidgetItem[]>([]);
  const [deadlines, setDeadlines] = useState<CanvasDeadline[]>([]);
  const [now, setNow] = useState(() => new Date());
  const [semesterName, setSemesterName] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [options, setOptions] = useState<WidgetOptions>({
    alwaysOnTop: true,
    layer: "top",
    locked: false,
    compact: false,
    autoHideFullscreen: false,
  });
  const [todoConfig, setTodoConfig] = useState<WidgetTodoConfig>({
    mode: "hybrid",
    autoDays: 7,
    pinnedIds: [],
    syncContent: true,
  });
  const [configLoaded, setConfigLoaded] = useState(false);
  const [cornerMenuOpen, setCornerMenuOpen] = useState(false);
  const [monitors, setMonitors] = useState<WidgetMonitorInfo[]>([]);
  const [selectedMonitor, setSelectedMonitor] = useState<number | undefined>(undefined);
  const [layerToast, setLayerToast] = useState<string | null>(null);
  const layerToastTimer = useRef<number | null>(null);
  const [optionError, setOptionError] = useState<string | null>(null);
  const [optionBusy, setOptionBusy] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const syncContentRef = useRef(true);
  syncContentRef.current = todoConfig.syncContent;

  useEffect(() => {
    return () => {
      if (layerToastTimer.current !== null) {
        window.clearTimeout(layerToastTimer.current);
      }
    };
  }, []);

  useEffect(() => {
    let active = true;
    void Promise.all([
      winApi.getDesktopWidgetOptions(),
      winApi.getDesktopWidgetTodoConfig().catch(
        (): WidgetTodoConfig => ({ mode: "hybrid", autoDays: 7, pinnedIds: [], syncContent: true }),
      ),
    ])
      .then(([nextOptions, nextTodo]) => {
        if (!active) return;
        setOptions(nextOptions);
        setTodoConfig(nextTodo);
        setConfigLoaded(true);
      })
      .catch((cause) => {
        if (active) {
          setOptionError(errorMessage(cause));
          setConfigLoaded(true);
        }
      });
    return () => {
      active = false;
    };
  }, []);

  const toggleOption = async (key: "locked" | "compact" | "autoHideFullscreen") => {
    if (optionBusy) return;
    setOptionBusy(true);
    try {
      const next = await winApi.setDesktopWidgetOptions({ ...options, [key]: !options[key] });
      setOptions(next);
      setOptionError(null);
    } catch (cause) {
      setOptionError(errorMessage(cause));
    } finally {
      setOptionBusy(false);
    }
  };

  const cycleLayer = async () => {
    if (optionBusy) return;
    const target = nextLayer(options.layer);
    setOptionBusy(true);
    try {
      const next = await winApi.setDesktopWidgetOptions({
        ...options,
        layer: target,
        alwaysOnTop: target === "top",
      });
      setOptions(next);
      setOptionError(null);
      const hintKey =
        next.layer === "desktop"
          ? "widget.layerHintDesktop"
          : next.layer === "top"
            ? "widget.layerHintTop"
            : "widget.layerHintNormal";
      setLayerToast(t(hintKey));
      if (layerToastTimer.current !== null) {
        window.clearTimeout(layerToastTimer.current);
      }
      layerToastTimer.current = window.setTimeout(() => {
        setLayerToast(null);
        layerToastTimer.current = null;
      }, 1500);
    } catch (cause) {
      setOptionError(errorMessage(cause));
    } finally {
      setOptionBusy(false);
    }
  };

  const toggleCornerMenu = async () => {
    const nextOpen = !cornerMenuOpen;
    setCornerMenuOpen(nextOpen);
    if (nextOpen) {
      try {
        const list = await winApi.listDesktopWidgetMonitors();
        setMonitors(list);
        const current = list.find((m) => m.isCurrent) ?? list.find((m) => m.isPrimary) ?? list[0];
        setSelectedMonitor(current?.index);
      } catch {
        setMonitors([]);
        setSelectedMonitor(undefined);
      }
    }
  };

  const snapCorner = async (corner: WidgetCorner) => {
    setCornerMenuOpen(false);
    try {
      await winApi.snapDesktopWidgetCorner(corner, monitors.length > 1 ? selectedMonitor : undefined);
      setOptionError(null);
    } catch (cause) {
      setOptionError(errorMessage(cause));
    }
  };

  useEffect(() => {
    const tick = setInterval(() => {
      if (!document.hidden) setNow(new Date());
    }, 30_000);
    return () => clearInterval(tick);
  }, []);

  const loadData = useCallback(async (force = false) => {
    if (!force && !syncContentRef.current) return;
    if (force) setRefreshing(true);
    try {
      const dashboard = await api.getDashboard();
      const semester = resolveActiveSemester(dashboard);
      if (!semester) {
        const [localEvents, nextDeadlines] = await Promise.all([
          api.listEvents(null),
          api.listCanvasDeadlines(false),
        ]);
        const combined = expandRecurringEvents(localEvents, null, [])
          .filter((event) => !event.completed)
          .map(parseEvent)
          .filter((item): item is WidgetItem => item !== null);
        setSemesterName(null);
        setItems(combined);
        setDeadlines(nextDeadlines);
        writeStoredSnapshot(null, combined, nextDeadlines);
        setError(null);
        return;
      }
      const [courses, exceptions, dates, events, nextDeadlines] = await Promise.all([
        api.listCourses(semester.id),
        api.listScheduleExceptions(semester.id),
        api.listSemesterDates(semester.id),
        api.listEvents(semester.id),
        api.listCanvasDeadlines(false),
      ]);
      const projected = courseSessionsToCalendarEvents(courses, semester, exceptions, dates);
      const academic = semesterDatesToCalendarEvents(dates);
      const expandedEvents = expandRecurringEvents(events, semester, dates);
      const combined = [...projected, ...expandedEvents, ...academic]
        .filter((event) => !event.completed)
        .map(parseEvent)
        .filter((item): item is WidgetItem => item !== null);
      setSemesterName(semester.name);
      setItems(combined);
      setDeadlines(nextDeadlines);
      writeStoredSnapshot(semester.name, combined, nextDeadlines);
      setError(null);
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      if (force) setRefreshing(false);
    }
  }, []);

  useEffect(() => {
    if (!configLoaded) return;
    if (todoConfig.syncContent) {
      void loadData(true);
    } else {
      const cached = readStoredSnapshot();
      if (cached) {
        setSemesterName(cached.semesterName);
        setItems(cached.items);
        setDeadlines(cached.deadlines);
      } else {
        void loadData(true);
      }
    }
  }, [configLoaded, todoConfig.syncContent, loadData]);

  useEffect(() => {
    let disposed = false;
    const stops: Array<() => void> = [];

    const timer = setInterval(() => {
      if (!document.hidden && syncContentRef.current) {
        void loadData(false);
      }
    }, 60_000);

    const onVisibility = () => {
      if (!document.hidden) {
        setNow(new Date());
        if (syncContentRef.current) {
          void loadData(false);
        }
      }
    };
    document.addEventListener("visibilitychange", onVisibility);

    const subscribe = <T,>(event: string, handler: (payload: T) => void) => {
      void listen<T>(event, (ev) => {
        if (!disposed) handler(ev.payload);
      })
        .then((stop) => {
          if (disposed) stop();
          else stops.push(stop);
        })
        .catch(() => {});
    };

    subscribe<WidgetOptions>("widget-options-updated", (next) => {
      setOptions(next);
    });
    subscribe<WidgetTodoConfig>("widget-todo-config-updated", (next) => {
      setTodoConfig(next);
      if (next.syncContent) {
        void loadData(true);
      }
    });
    subscribe("canvas-feed-synced", () => {
      if (syncContentRef.current) void loadData(false);
    });
    subscribe("workspace-data-updated", () => {
      if (syncContentRef.current) void loadData(false);
    });

    return () => {
      disposed = true;
      for (const stop of stops) stop();
      clearInterval(timer);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [loadData]);

  // Nearest upcoming schedule: today's remaining unfinished items first; if none
  // remain today, fall back to the nearest future unfinished items (matching CalendarPage).
  const { next, remaining, isFutureFallback } = useMemo(() => {
    const today = startOfDay(now).getTime();
    const tomorrow = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1).getTime();
    const current = now.getTime();

    const allUpcoming = items
      .filter((item) => item.end.getTime() > current)
      .sort((left, right) => left.start.getTime() - right.start.getTime());

    const todayUpcoming = allUpcoming.filter((item) => {
      const start = item.allDay ? startOfDay(item.start).getTime() : item.start.getTime();
      return start < tomorrow && item.end.getTime() > today;
    });

    if (todayUpcoming.length > 0) {
      return {
        next: todayUpcoming[0],
        remaining: todayUpcoming.slice(1, 3),
        isFutureFallback: false,
      };
    }

    return {
      next: allUpcoming[0] ?? null,
      remaining: allUpcoming.slice(1, 3),
      isFutureFallback: allUpcoming.length > 0,
    };
  }, [items, now]);

  // Active (unfinished, non-removed) ToDo pool for manual selection & display
  const activeTodos = useMemo(() => {
    return deadlines.filter(
      (item) => !item.cancelled && !item.removed && item.submissionStatus !== "submitted",
    );
  }, [deadlines]);

  const pinnedSet = useMemo(() => new Set(todoConfig.pinnedIds), [todoConfig.pinnedIds]);

  const visibleTodos = useMemo(() => {
    const currentMs = now.getTime();
    const horizonMs = currentMs + todoConfig.autoDays * DAY_MS;

    return activeTodos
      .map((item) => {
        const dueMs = parseDeadlineMs(item, effectiveDue(item));
        const displayStr = displayDeadlineTime(item);
        const displayMs = parseDeadlineMs(item, displayStr);
        const missed = dueMs !== null && dueMs < currentMs;
        const inAutoWindow =
          missed || (displayMs !== null && displayMs >= currentMs && displayMs <= horizonMs);
        const pinned = pinnedSet.has(item.id);
        return { item, dueMs, displayMs, missed, inAutoWindow, pinned };
      })
      .filter((entry) => {
        if (todoConfig.mode === "auto") return entry.inAutoWindow;
        if (todoConfig.mode === "manual") return entry.pinned;
        return entry.inAutoWindow || entry.pinned;
      })
      .sort((left, right) => {
        if (left.missed !== right.missed) return left.missed ? -1 : 1;
        const lm = left.displayMs ?? Number.POSITIVE_INFINITY;
        const rm = right.displayMs ?? Number.POSITIVE_INFINITY;
        if (lm !== rm) return lm - rm;
        return left.item.title.localeCompare(right.item.title);
      });
  }, [activeTodos, now, pinnedSet, todoConfig.autoDays, todoConfig.mode]);

  const completeTodo = async (item: CanvasDeadline) => {
    try {
      await api.setCanvasSubmission(item.id, true);
      setDeadlines((current) => {
        const next = current.map((entry) =>
          entry.id === item.id ? { ...entry, submissionStatus: "submitted" as const } : entry,
        );
        writeStoredSnapshot(semesterName, items, next);
        return next;
      });
    } catch (cause) {
      setOptionError(errorMessage(cause));
    }
  };

  const formatScheduleTime = (item: WidgetItem, includeDate: boolean) => {
    if (item.allDay) {
      return includeDate && !isSameDay(item.start, now)
        ? `${formatMonthDayWeekday(item.start, locale)} · ${t("widget.allDay")}`
        : t("widget.allDay");
    }
    if (includeDate && !isSameDay(item.start, now)) {
      return formatDateTimeShort(item.start, locale);
    }
    return `${formatTime(item.start, locale)} – ${formatTime(item.end, locale)}`;
  };

  const layerIcon: IconName =
    options.layer === "desktop"
      ? "layer-desktop"
      : options.layer === "top"
        ? "pin-top"
        : "layer-normal";

  const layerTooltip = t("widget.layerCycleTooltip", {
    current:
      options.layer === "desktop"
        ? t("widget.layerHintDesktop")
        : options.layer === "top"
          ? t("widget.layerHintTop")
          : t("widget.layerHintNormal"),
  });

  const controlButtons: Array<{
    key: "locked" | "compact" | "autoHideFullscreen";
    icon: IconName;
    label: string;
  }> = [
    { key: "locked", icon: options.locked ? "lock" : "unlock", label: t("widget.lockPosition") },
    { key: "compact", icon: "compact", label: t("widget.compact") },
    { key: "autoHideFullscreen", icon: "fullscreen-off", label: t("widget.autoHideFullscreen") },
  ];

  const dateLabel = formatMonthDayWeekday(now, locale);

  return (
    <div className={`widget-shell${options.compact ? " is-compact" : ""}`}>
      <header className="widget-header" data-tauri-drag-region={options.locked ? undefined : ""}>
        <div className="widget-header__title" data-tauri-drag-region={options.locked ? undefined : ""}>
          <span className="widget-header__date">{dateLabel}</span>
          <span className="widget-header__clock">{formatTime(now, locale)}</span>
        </div>

        <div className="widget-toolbar-pill">
          <button
            type="button"
            className={`widget-icon-btn widget-icon-btn--layer-${options.layer}`}
            aria-label={layerTooltip}
            title={layerTooltip}
            disabled={optionBusy}
            onClick={() => void cycleLayer()}
          >
            <Icon name={layerIcon} size={13} />
          </button>
          {controlButtons.map((control) => (
            <button
              key={control.key}
              type="button"
              className="widget-icon-btn"
              aria-label={control.label}
              title={control.label}
              aria-pressed={options[control.key]}
              disabled={optionBusy}
              onClick={() => void toggleOption(control.key)}
            >
              <Icon name={control.icon} size={13} />
            </button>
          ))}
          <button
            type="button"
            className="widget-icon-btn"
            aria-label={t("widget.snapCorner")}
            title={t("widget.snapCorner")}
            aria-pressed={cornerMenuOpen}
            onClick={() => void toggleCornerMenu()}
          >
            <Icon name="corners" size={13} />
          </button>
          <span className="widget-toolbar-divider" aria-hidden="true" />
          <button
            type="button"
            className="widget-icon-btn widget-icon-btn--close"
            aria-label={t("widget.hide")}
            title={t("widget.hide")}
            onClick={() => void winApi.hideDesktopWidget()}
          >
            <Icon name="close" size={13} />
          </button>
        </div>
      </header>

      {cornerMenuOpen && (
        <div className="widget-corner-popover" role="dialog" aria-label={t("widget.snapCorner")}>
          {monitors.length > 1 && (
            <div className="widget-corner-monitors">
              {monitors.map((mon) => (
                <button
                  key={mon.index}
                  type="button"
                  className={`widget-corner-mon-pill${selectedMonitor === mon.index ? " is-active" : ""}`}
                  onClick={() => setSelectedMonitor(mon.index)}
                >
                  {t("widget.displayShort", { index: mon.index + 1 })}
                </button>
              ))}
            </div>
          )}
          <div className="widget-corner-grid">
            {(
              [
                ["top-left", "↖", t("widget.cornerTopLeft")],
                ["top-right", "↗", t("widget.cornerTopRight")],
                ["bottom-left", "↙", t("widget.cornerBottomLeft")],
                ["bottom-right", "↘", t("widget.cornerBottomRight")],
              ] as Array<[WidgetCorner, string, string]>
            ).map(([corner, arrow, label]) => (
              <button
                key={corner}
                type="button"
                className="widget-corner-btn"
                onClick={() => void snapCorner(corner)}
              >
                <span aria-hidden="true">{arrow}</span>
                <span>{label}</span>
              </button>
            ))}
          </div>
        </div>
      )}

      {layerToast && (
        <div className="widget-layer-toast" role="status">
          {layerToast}
        </div>
      )}

      {optionError && (
        <p className="widget-alert" role="alert">
          {optionError}
        </p>
      )}

      <div className="widget-body-content">
        {error ? (
          <p className="widget-empty-text">{error}</p>
        ) : !semesterName && !next ? (
          <section className="widget-hero widget-hero--muted">
            <span className="widget-pill">{t("widget.kicker")}</span>
            <h2>{t("widget.noSemester")}</h2>
          </section>
        ) : next ? (
          <>
            <section className="widget-hero">
              <div className="widget-hero__meta">
                <span className="widget-pill">
                  {isFutureFallback ? t("widget.upcoming") : t("widget.next")}
                </span>
                <span className="widget-hero__time">{formatScheduleTime(next, true)}</span>
              </div>
              <h2>{next.title}</h2>
              {next.location && (
                <p className="widget-hero__loc">
                  <Icon name="pin" size={12} />
                  <span>{next.location}</span>
                </p>
              )}
            </section>

            {!options.compact && remaining.length > 0 && (
              <section className="widget-list-section">
                <span className="widget-section-label">
                  {isFutureFallback ? t("widget.upcoming") : t("widget.todayRemaining")}
                </span>
                <div className="widget-list">
                  {remaining.map((item) => (
                    <div key={item.id} className="widget-list-row">
                      <span className="widget-list-row__time">
                        {item.allDay
                          ? t("widget.allDay")
                          : !isSameDay(item.start, now)
                            ? formatMonthDayTime(item.start, locale)
                            : formatTime(item.start, locale)}
                      </span>
                      <div className="widget-list-row__copy">
                        <strong>{item.title}</strong>
                        {item.location && <small>{item.location}</small>}
                      </div>
                    </div>
                  ))}
                </div>
              </section>
            )}
          </>
        ) : (
          <section className="widget-hero widget-hero--muted">
            <span className="widget-pill">{t("widget.next")}</span>
            <h2>{t("widget.noUpcoming")}</h2>
            {semesterName && <p className="widget-hero__loc">{semesterName}</p>}
          </section>
        )}

        {/* ToDo Section — shown only in full view; compact view stays focused on the next event */}
        {!options.compact && (
          <section className="widget-todo-section">
            <div className="widget-todo-head">
              <div className="widget-todo-head__left">
                <span className="widget-section-label">{t("widget.todoTitle")}</span>
                <span className="widget-count-pill">{visibleTodos.length}</span>
                {!todoConfig.syncContent && (
                  <span className="widget-sync-badge">{t("widget.syncOff")}</span>
                )}
              </div>
              <div className="widget-todo-head__actions">
                <button
                  type="button"
                  className="widget-mini-btn"
                  title={t("widget.manualRefresh")}
                  aria-label={t("widget.manualRefresh")}
                  disabled={refreshing}
                  onClick={() => void loadData(true)}
                >
                  <Icon name="refresh" size={12} />
                </button>
              </div>
            </div>

            {visibleTodos.length === 0 ? (
              <p className="widget-todo-empty">{t("widget.todoEmpty")}</p>
            ) : (
              <div className="widget-todo-list">
                {visibleTodos.slice(0, 6).map(({ item, displayMs, missed, pinned }) => (
                  <div key={item.id} className={`widget-todo-row${missed ? " is-missed" : ""}`}>
                    <button
                      type="button"
                      className="widget-todo-check"
                      onClick={() => void completeTodo(item)}
                      aria-label={t("canvas.markSubmitted")}
                      title={t("canvas.markSubmitted")}
                    >
                      <Icon name="check" size={10} />
                    </button>
                    <div className="widget-todo-row__copy">
                      <strong>{item.title}</strong>
                    </div>
                    {item.url && (
                      <button
                        type="button"
                        className="widget-todo-link"
                        onClick={() => void winApi.openExternalUrl(item.url!)}
                        aria-label={t("canvas.openUrl")}
                        title={item.url}
                      >
                        <Icon name="external-link" size={11} />
                      </button>
                    )}
                    {pinned && todoConfig.mode === "hybrid" && (
                      <span className="widget-todo-pin-dot" title={t("todo.pinnedInWidget")}>
                        <Icon name="pin-top" size={10} />
                      </span>
                    )}
                    <time className="widget-todo-row__time">
                      {missed
                        ? t("widget.todoMissed")
                        : displayMs !== null
                          ? formatMonthDayTime(new Date(displayMs), locale)
                          : ""}
                    </time>
                  </div>
                ))}
              </div>
            )}
          </section>
        )}
      </div>

      <footer className="widget-footer">
        <span className="widget-footer__semester">
          {semesterName ?? t("widget.noSemester")}
        </span>
        <button
          type="button"
          className="widget-open-btn"
          onClick={() => void winApi.openMainWindow()}
        >
          <Icon name="calendar" size={13} />
          <span>{t("widget.open")}</span>
        </button>
      </footer>
    </div>
  );
}
