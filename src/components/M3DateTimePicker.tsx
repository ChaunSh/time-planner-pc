import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Icon } from "./Icon";
import { usePreferences } from "../i18n";

export type M3DateTimeMode = "date" | "datetime-local" | "time";

interface M3DateTimePickerProps {
  mode: M3DateTimeMode;
  value: string;
  onChange: (nextValue: string) => void;
  required?: boolean;
  disabled?: boolean;
  compact?: boolean;
  placeholder?: string;
  className?: string;
  "aria-label"?: string;
}

function pad2(n: number): string {
  return String(n).padStart(2, "0");
}

function parseDateParts(value: string): { year: number; month: number; day: number } | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(value.trim());
  if (!match) return null;
  const year = Number(match[1]);
  const month = Number(match[2]) - 1;
  const day = Number(match[3]);
  if (!Number.isFinite(year) || month < 0 || month > 11 || day < 1 || day > 31) return null;
  return { year, month, day };
}

function parseTimeParts(value: string, mode: M3DateTimeMode): { hour: number; minute: number } | null {
  const match =
    mode === "time"
      ? /^(\d{2}):(\d{2})/.exec(value.trim())
      : /T(\d{2}):(\d{2})/.exec(value.trim());
  if (!match) return null;
  const hour = Number(match[1]);
  const minute = Number(match[2]);
  if (hour < 0 || hour > 23 || minute < 0 || minute > 59) return null;
  return { hour, minute };
}

function formatDateKey(year: number, month: number, day: number): string {
  return `${year}-${pad2(month + 1)}-${pad2(day)}`;
}

function buildCalendarCells(year: number, month: number) {
  const first = new Date(year, month, 1);
  // Monday-first offset (Mon=0 .. Sun=6)
  const lead = (first.getDay() + 6) % 7;
  const start = new Date(year, month, 1 - lead);
  const cells: Array<{ year: number; month: number; day: number; outside: boolean }> = [];
  for (let i = 0; i < 42; i++) {
    const d = new Date(start.getFullYear(), start.getMonth(), start.getDate() + i);
    cells.push({
      year: d.getFullYear(),
      month: d.getMonth(),
      day: d.getDate(),
      outside: d.getMonth() !== month,
    });
  }
  return cells;
}

const HOURS = Array.from({ length: 24 }, (_, i) => i);
const MINUTES = Array.from({ length: 60 }, (_, i) => i);

export function M3DateTimePicker({
  mode,
  value,
  onChange,
  required = false,
  disabled = false,
  compact = false,
  placeholder,
  className,
  "aria-label": ariaLabel,
}: M3DateTimePickerProps) {
  const { language } = usePreferences();
  const isZh = language === "zh";
  const locale = isZh ? "zh-CN" : "en-US";

  const triggerRef = useRef<HTMLButtonElement>(null);
  const popoverRef = useRef<HTMLDivElement>(null);
  const hourListRef = useRef<HTMLDivElement>(null);
  const minuteListRef = useRef<HTMLDivElement>(null);

  const [open, setOpen] = useState(false);
  const [pickingMonthYear, setPickingMonthYear] = useState(false);
  const [coords, setCoords] = useState<{ top: number; left: number } | null>(null);

  const selectedDate = useMemo(() => (mode === "time" ? null : parseDateParts(value)), [mode, value]);
  const selectedTime = useMemo(() => (mode === "date" ? null : parseTimeParts(value, mode)), [mode, value]);

  const today = useMemo(() => {
    const d = new Date();
    return { year: d.getFullYear(), month: d.getMonth(), day: d.getDate() };
  }, [open]);

  const [viewYear, setViewYear] = useState(() => selectedDate?.year ?? new Date().getFullYear());
  const [viewMonth, setViewMonth] = useState(() => selectedDate?.month ?? new Date().getMonth());

  useEffect(() => {
    if (!open) return;
    const base = selectedDate ?? today;
    setViewYear(base.year);
    setViewMonth(base.month);
    setPickingMonthYear(false);
  }, [open, selectedDate, today]);

  const updatePosition = useCallback(() => {
    const el = triggerRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const popWidth = mode === "datetime-local" ? 452 : mode === "date" ? 304 : 186;
    const popHeight = mode === "time" ? 300 : 374;
    const gap = 8;
    const spaceBelow = window.innerHeight - rect.bottom - gap;
    const spaceAbove = rect.top - gap;
    const top =
      spaceBelow >= popHeight || spaceBelow >= spaceAbove
        ? Math.min(rect.bottom + gap, Math.max(12, window.innerHeight - popHeight - 12))
        : Math.max(12, rect.top - popHeight - gap);
    const left = Math.max(12, Math.min(rect.left, window.innerWidth - popWidth - 12));
    setCoords({ top, left });
  }, [mode]);

  useLayoutEffect(() => {
    if (!open) return;
    updatePosition();
    const onResize = () => updatePosition();
    const onScroll = () => updatePosition();
    window.addEventListener("resize", onResize);
    window.addEventListener("scroll", onScroll, true);
    return () => {
      window.removeEventListener("resize", onResize);
      window.removeEventListener("scroll", onScroll, true);
    };
  }, [open, updatePosition]);

  // Auto-scroll active hour & minute into center when opened
  useEffect(() => {
    if (!open || mode === "date") return;
    const frame = window.requestAnimationFrame(() => {
      const activeH = hourListRef.current?.querySelector<HTMLElement>(".is-selected");
      const activeM = minuteListRef.current?.querySelector<HTMLElement>(".is-selected");
      activeH?.scrollIntoView({ block: "center" });
      activeM?.scrollIntoView({ block: "center" });
    });
    return () => window.cancelAnimationFrame(frame);
  }, [open, mode]);

  // Close on outside click or Escape
  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: MouseEvent) => {
      const target = event.target as Node;
      if (triggerRef.current?.contains(target) || popoverRef.current?.contains(target)) return;
      setOpen(false);
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        setOpen(false);
        triggerRef.current?.focus();
      }
    };
    document.addEventListener("mousedown", onPointerDown);
    document.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown, true);
    };
  }, [open]);

  const emitDateTime = (
    datePart: { year: number; month: number; day: number },
    timePart: { hour: number; minute: number },
  ) => {
    onChange(`${formatDateKey(datePart.year, datePart.month, datePart.day)}T${pad2(timePart.hour)}:${pad2(timePart.minute)}`);
  };

  const handleSelectDay = (year: number, month: number, day: number) => {
    if (mode === "date") {
      onChange(formatDateKey(year, month, day));
      setOpen(false);
      return;
    }
    const time = selectedTime ?? { hour: 23, minute: 59 };
    emitDateTime({ year, month, day }, time);
    setViewYear(year);
    setViewMonth(month);
  };

  const handleSelectHour = (hour: number) => {
    const minute = selectedTime?.minute ?? 0;
    if (mode === "time") {
      onChange(`${pad2(hour)}:${pad2(minute)}`);
      return;
    }
    const date = selectedDate ?? today;
    emitDateTime(date, { hour, minute });
  };

  const handleSelectMinute = (minute: number) => {
    const hour = selectedTime?.hour ?? new Date().getHours();
    if (mode === "time") {
      onChange(`${pad2(hour)}:${pad2(minute)}`);
      return;
    }
    const date = selectedDate ?? today;
    emitDateTime(date, { hour, minute });
  };

  const handleTodayOrNow = () => {
    const now = new Date();
    if (mode === "date") {
      onChange(formatDateKey(now.getFullYear(), now.getMonth(), now.getDate()));
      setOpen(false);
    } else if (mode === "time") {
      onChange(`${pad2(now.getHours())}:${pad2(now.getMinutes())}`);
    } else {
      emitDateTime(
        { year: now.getFullYear(), month: now.getMonth(), day: now.getDate() },
        { hour: now.getHours(), minute: now.getMinutes() },
      );
      setViewYear(now.getFullYear());
      setViewMonth(now.getMonth());
    }
  };

  const shiftMonth = (delta: number) => {
    const d = new Date(viewYear, viewMonth + delta, 1);
    setViewYear(d.getFullYear());
    setViewMonth(d.getMonth());
  };

  const displayLabel = useMemo(() => {
    if (!value.trim()) return "";
    if (mode === "time") {
      return selectedTime ? `${pad2(selectedTime.hour)}:${pad2(selectedTime.minute)}` : value;
    }
    if (!selectedDate) return value;
    const dateStr = formatDateKey(selectedDate.year, selectedDate.month, selectedDate.day);
    if (mode === "date") return dateStr;
    const timeStr = selectedTime ? `${pad2(selectedTime.hour)}:${pad2(selectedTime.minute)}` : "00:00";
    return `${dateStr}  ${timeStr}`;
  }, [value, mode, selectedDate, selectedTime]);

  const weekdayLabels = useMemo(() => {
    // 2024-01-01 is a Monday
    return Array.from({ length: 7 }, (_, i) =>
      new Intl.DateTimeFormat(locale, { weekday: "narrow" }).format(new Date(2024, 0, 1 + i)),
    );
  }, [locale]);

  const monthHeading = useMemo(() => {
    return new Intl.DateTimeFormat(locale, { year: "numeric", month: "long" }).format(
      new Date(viewYear, viewMonth, 1),
    );
  }, [locale, viewYear, viewMonth]);

  const monthShortNames = useMemo(() => {
    return Array.from({ length: 12 }, (_, m) =>
      new Intl.DateTimeFormat(locale, { month: "short" }).format(new Date(2024, m, 1)),
    );
  }, [locale]);

  const cells = useMemo(() => buildCalendarCells(viewYear, viewMonth), [viewYear, viewMonth]);

  const defaultPlaceholder =
    placeholder ??
    (mode === "time"
      ? isZh ? "选择时间" : "Select time"
      : mode === "date"
        ? isZh ? "选择日期" : "Select date"
        : isZh ? "选择日期和时间" : "Select date & time");

  const activeHour = selectedTime?.hour ?? null;
  const activeMinute = selectedTime?.minute ?? null;

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        disabled={disabled}
        aria-label={ariaLabel ?? defaultPlaceholder}
        aria-expanded={open}
        aria-haspopup="dialog"
        className={`m3-picker-trigger${compact ? " is-compact" : ""}${open ? " is-open" : ""}${!displayLabel ? " is-empty" : ""}${className ? ` ${className}` : ""}`}
        onClick={() => {
          if (!disabled) setOpen((prev) => !prev);
        }}
      >
        <span className="m3-picker-trigger__text">{displayLabel || defaultPlaceholder}</span>
        <span className="m3-picker-trigger__icon" aria-hidden="true">
          <Icon name={mode === "time" ? "clock" : "calendar"} size={compact ? 13 : 15} />
        </span>
      </button>

      {open &&
        coords &&
        createPortal(
          <div
            ref={popoverRef}
            className={`m3-picker-popover m3-picker-popover--${mode}`}
            style={{ top: coords.top, left: coords.left }}
            role="dialog"
            aria-label={ariaLabel ?? defaultPlaceholder}
          >
            <div className="m3-picker-body">
              {mode !== "time" && (
                <div className="m3-picker-cal">
                  <div className="m3-picker-cal__head">
                    <button
                      type="button"
                      className="m3-picker-month-toggle"
                      onClick={() => setPickingMonthYear((prev) => !prev)}
                      aria-expanded={pickingMonthYear}
                    >
                      <span>{monthHeading}</span>
                      <svg
                        width="13"
                        height="13"
                        viewBox="0 0 24 24"
                        fill="none"
                        stroke="currentColor"
                        strokeWidth="2.3"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                        style={{ transform: pickingMonthYear ? "rotate(180deg)" : undefined }}
                      >
                        <path d="m6 9 6 6 6-6" />
                      </svg>
                    </button>

                    <div className="m3-picker-nav">
                      <button
                        type="button"
                        className="m3-picker-nav-btn"
                        aria-label={isZh ? "上个月" : "Previous month"}
                        onClick={() => (pickingMonthYear ? setViewYear((y) => y - 1) : shiftMonth(-1))}
                      >
                        <Icon name="chevron-left" size={15} />
                      </button>
                      <button
                        type="button"
                        className="m3-picker-nav-btn"
                        aria-label={isZh ? "下个月" : "Next month"}
                        onClick={() => (pickingMonthYear ? setViewYear((y) => y + 1) : shiftMonth(1))}
                      >
                        <Icon name="chevron-right" size={15} />
                      </button>
                    </div>
                  </div>

                  {pickingMonthYear ? (
                    <div className="m3-picker-ym">
                      <div className="m3-picker-year-strip">
                        {Array.from({ length: 5 }, (_, idx) => viewYear - 2 + idx).map((yr) => (
                          <button
                            key={yr}
                            type="button"
                            className={`m3-picker-ym-pill${yr === viewYear ? " is-selected" : ""}`}
                            onClick={() => setViewYear(yr)}
                          >
                            {yr}
                          </button>
                        ))}
                      </div>
                      <div className="m3-picker-month-grid">
                        {monthShortNames.map((label, mIdx) => (
                          <button
                            key={mIdx}
                            type="button"
                            className={`m3-picker-ym-pill${mIdx === viewMonth ? " is-selected" : ""}`}
                            onClick={() => {
                              setViewMonth(mIdx);
                              setPickingMonthYear(false);
                            }}
                          >
                            {label}
                          </button>
                        ))}
                      </div>
                    </div>
                  ) : (
                    <>
                      <div className="m3-picker-weekdays">
                        {weekdayLabels.map((w, idx) => (
                          <span key={idx}>{w}</span>
                        ))}
                      </div>
                      <div className="m3-picker-days">
                        {cells.map((cell) => {
                          const isSelected =
                            selectedDate !== null &&
                            selectedDate.year === cell.year &&
                            selectedDate.month === cell.month &&
                            selectedDate.day === cell.day;
                          const isToday =
                            today.year === cell.year &&
                            today.month === cell.month &&
                            today.day === cell.day;
                          return (
                            <button
                              key={`${cell.year}-${cell.month}-${cell.day}`}
                              type="button"
                              className={`m3-picker-day${cell.outside ? " is-outside" : ""}${isToday ? " is-today" : ""}${isSelected ? " is-selected" : ""}`}
                              onClick={() => handleSelectDay(cell.year, cell.month, cell.day)}
                            >
                              {cell.day}
                            </button>
                          );
                        })}
                      </div>
                    </>
                  )}
                </div>
              )}

              {mode !== "date" && (
                <div className="m3-picker-time">
                  <div className="m3-picker-time__head">
                    <span>{isZh ? "时" : "Hr"}</span>
                    <span>{isZh ? "分" : "Min"}</span>
                  </div>
                  <div className="m3-picker-time__cols">
                    <div ref={hourListRef} className="m3-picker-time__col">
                      {HOURS.map((h) => (
                        <button
                          key={h}
                          type="button"
                          className={`m3-picker-time__cell${activeHour === h ? " is-selected" : ""}`}
                          onClick={() => handleSelectHour(h)}
                        >
                          {pad2(h)}
                        </button>
                      ))}
                    </div>
                    <div ref={minuteListRef} className="m3-picker-time__col">
                      {MINUTES.map((m) => (
                        <button
                          key={m}
                          type="button"
                          className={`m3-picker-time__cell${activeMinute === m ? " is-selected" : ""}`}
                          onClick={() => handleSelectMinute(m)}
                        >
                          {pad2(m)}
                        </button>
                      ))}
                    </div>
                  </div>
                </div>
              )}
            </div>

            <div className="m3-picker-footer">
              <div className="m3-picker-footer__left">
                {!required && value && (
                  <button
                    type="button"
                    className="m3-picker-foot-btn m3-picker-foot-btn--text"
                    onClick={() => {
                      onChange("");
                      setOpen(false);
                    }}
                  >
                    {isZh ? "清除" : "Clear"}
                  </button>
                )}
                <button
                  type="button"
                  className="m3-picker-foot-btn m3-picker-foot-btn--tonal"
                  onClick={handleTodayOrNow}
                >
                  {mode === "date"
                    ? isZh ? "今天" : "Today"
                    : isZh ? "此刻" : "Now"}
                </button>
              </div>
              {mode !== "date" && (
                <button
                  type="button"
                  className="m3-picker-foot-btn m3-picker-foot-btn--filled"
                  onClick={() => setOpen(false)}
                >
                  {isZh ? "确定" : "Done"}
                </button>
              )}
            </div>
          </div>,
          document.body,
        )}
    </>
  );
}
