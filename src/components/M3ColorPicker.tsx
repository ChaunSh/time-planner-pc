import { useCallback, useEffect, useLayoutEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import { createPortal } from "react-dom";
import { Icon } from "./Icon";
import { usePreferences } from "../i18n";

interface M3ColorPickerProps {
  value: string;
  onChange: (nextHex: string) => void;
  disabled?: boolean;
  "aria-label"?: string;
}

const PRESET_SWATCHES = [
  "#4f46e5", // Indigo
  "#2563eb", // Royal Blue
  "#0284c7", // Ocean
  "#0891b2", // Cyan
  "#0f766e", // Teal
  "#15803d", // Forest
  "#65a30d", // Olive
  "#ca8a04", // Ochre
  "#d97706", // Amber
  "#ea580c", // Coral
  "#dc2626", // Crimson
  "#e11d48", // Rose
  "#db2777", // Pink
  "#9333ea", // Purple
  "#7c3aed", // Violet
  "#475569", // Slate
] as const;

function normalizeHex(raw: string): string | null {
  const trimmed = raw.trim().replace(/^#/, "");
  if (/^[0-9a-fA-F]{3}$/.test(trimmed)) {
    const expanded = trimmed
      .split("")
      .map((c) => c + c)
      .join("")
      .toLowerCase();
    return `#${expanded}`;
  }
  if (/^[0-9a-fA-F]{6}$/.test(trimmed)) {
    return `#${trimmed.toLowerCase()}`;
  }
  return null;
}

function hexToRgb(hex: string): [number, number, number] {
  const clean = (normalizeHex(hex) ?? "#4f46e5").slice(1);
  return [
    parseInt(clean.slice(0, 2), 16),
    parseInt(clean.slice(2, 4), 16),
    parseInt(clean.slice(4, 6), 16),
  ];
}

function rgbToHex(r: number, g: number, b: number): string {
  const toHex = (v: number) => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, "0");
  return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
}

function rgbToHsv(r: number, g: number, b: number): { h: number; s: number; v: number } {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const d = max - min;
  let h = 0;
  if (d !== 0) {
    if (max === rn) h = ((gn - bn) / d) % 6;
    else if (max === gn) h = (bn - rn) / d + 2;
    else h = (rn - gn) / d + 4;
    h *= 60;
    if (h < 0) h += 360;
  }
  const s = max === 0 ? 0 : d / max;
  return { h, s, v: max };
}

function hsvToHex(h: number, s: number, v: number): string {
  const c = v * s;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = v - c;
  let r = 0;
  let g = 0;
  let b = 0;
  if (h < 60) [r, g, b] = [c, x, 0];
  else if (h < 120) [r, g, b] = [x, c, 0];
  else if (h < 180) [r, g, b] = [0, c, x];
  else if (h < 240) [r, g, b] = [0, x, c];
  else if (h < 300) [r, g, b] = [x, 0, c];
  else [r, g, b] = [c, 0, x];
  return rgbToHex((r + m) * 255, (g + m) * 255, (b + m) * 255);
}

function isLightColor(hex: string): boolean {
  const [r, g, b] = hexToRgb(hex);
  return (0.299 * r + 0.587 * g + 0.114 * b) / 255 > 0.68;
}

export function M3ColorPicker({
  value,
  onChange,
  disabled = false,
  "aria-label": ariaLabel,
}: M3ColorPickerProps) {
  const { language } = usePreferences();
  const isZh = language === "zh";
  const safeHex = normalizeHex(value) ?? "#4f46e5";

  const triggerRef = useRef<HTMLButtonElement>(null);
  const popoverRef = useRef<HTMLDivElement>(null);
  const svRef = useRef<HTMLDivElement>(null);
  const hueRef = useRef<HTMLDivElement>(null);

  const [open, setOpen] = useState(false);
  const [coords, setCoords] = useState<{ top: number; left: number } | null>(null);
  const [hsv, setHsv] = useState(() => {
    const [r, g, b] = hexToRgb(safeHex);
    return rgbToHsv(r, g, b);
  });
  const [hexDraft, setHexDraft] = useState(safeHex.toUpperCase());

  useEffect(() => {
    const [r, g, b] = hexToRgb(safeHex);
    const parsed = rgbToHsv(r, g, b);
    setHsv((prev) => ({
      h: parsed.s === 0 ? prev.h : parsed.h,
      s: parsed.s,
      v: parsed.v,
    }));
    setHexDraft(safeHex.toUpperCase());
  }, [safeHex]);

  const updatePosition = useCallback(() => {
    const el = triggerRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const popWidth = 286;
    const popHeight = 356;
    const gap = 8;
    const spaceBelow = window.innerHeight - rect.bottom - gap;
    const spaceAbove = rect.top - gap;
    const top =
      spaceBelow >= popHeight || spaceBelow >= spaceAbove
        ? Math.min(rect.bottom + gap, Math.max(12, window.innerHeight - popHeight - 12))
        : Math.max(12, rect.top - popHeight - gap);
    const left = Math.max(12, Math.min(rect.right - popWidth, window.innerWidth - popWidth - 12));
    setCoords({ top, left });
  }, []);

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

  const applySvFromClient = (clientX: number, clientY: number) => {
    const box = svRef.current?.getBoundingClientRect();
    if (!box || box.width <= 0 || box.height <= 0) return;
    const s = Math.max(0, Math.min(1, (clientX - box.left) / box.width));
    const v = Math.max(0, Math.min(1, 1 - (clientY - box.top) / box.height));
    const nextHsv = { ...hsv, s, v };
    setHsv(nextHsv);
    const nextHex = hsvToHex(nextHsv.h, nextHsv.s, nextHsv.v);
    setHexDraft(nextHex.toUpperCase());
    onChange(nextHex);
  };

  const applyHueFromClient = (clientX: number) => {
    const box = hueRef.current?.getBoundingClientRect();
    if (!box || box.width <= 0) return;
    const ratio = Math.max(0, Math.min(1, (clientX - box.left) / box.width));
    const h = Math.min(359.9, ratio * 360);
    const nextHsv = { ...hsv, h };
    setHsv(nextHsv);
    const nextHex = hsvToHex(nextHsv.h, nextHsv.s, nextHsv.v);
    setHexDraft(nextHex.toUpperCase());
    onChange(nextHex);
  };

  const onSvPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    event.currentTarget.setPointerCapture(event.pointerId);
    applySvFromClient(event.clientX, event.clientY);
  };

  const onSvPointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (!event.currentTarget.hasPointerCapture(event.pointerId)) return;
    applySvFromClient(event.clientX, event.clientY);
  };

  const onHuePointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    event.currentTarget.setPointerCapture(event.pointerId);
    applyHueFromClient(event.clientX);
  };

  const onHuePointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (!event.currentTarget.hasPointerCapture(event.pointerId)) return;
    applyHueFromClient(event.clientX);
  };

  const pureHueHex = hsvToHex(hsv.h, 1, 1);

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        disabled={disabled}
        aria-label={ariaLabel ?? (isZh ? "选择颜色" : "Choose color")}
        aria-expanded={open}
        aria-haspopup="dialog"
        className={`m3-color-trigger${open ? " is-open" : ""}`}
        onClick={() => {
          if (!disabled) setOpen((prev) => !prev);
        }}
      >
        <span className="m3-color-trigger__dot" style={{ backgroundColor: safeHex }} />
        <span className="m3-color-trigger__hex">{safeHex.toUpperCase()}</span>
        <span className="m3-select-trigger__chevron" aria-hidden="true">
          <svg
            width="14"
            height="14"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            strokeWidth="2.2"
            strokeLinecap="round"
            strokeLinejoin="round"
          >
            <path d="m6 9 6 6 6-6" />
          </svg>
        </span>
      </button>

      {open &&
        coords &&
        createPortal(
          <div
            ref={popoverRef}
            className="m3-color-popover"
            style={{ top: coords.top, left: coords.left }}
            role="dialog"
            aria-label={ariaLabel ?? (isZh ? "选择颜色" : "Choose color")}
          >
            <div className="m3-color-swatches">
              {PRESET_SWATCHES.map((swatch) => {
                const selected = swatch === safeHex;
                return (
                  <button
                    key={swatch}
                    type="button"
                    className={`m3-color-swatch${selected ? " is-selected" : ""}`}
                    style={{ backgroundColor: swatch, color: isLightColor(swatch) ? "#1b1b21" : "#ffffff" }}
                    aria-label={swatch.toUpperCase()}
                    aria-pressed={selected}
                    onClick={() => {
                      onChange(swatch);
                    }}
                  >
                    {selected && <Icon name="check" size={13} />}
                  </button>
                );
              })}
            </div>

            <div
              ref={svRef}
              className="m3-color-sv"
              style={{ backgroundColor: pureHueHex }}
              onPointerDown={onSvPointerDown}
              onPointerMove={onSvPointerMove}
            >
              <div className="m3-color-sv__white" />
              <div className="m3-color-sv__black" />
              <span
                className="m3-color-sv__thumb"
                style={{
                  left: `${hsv.s * 100}%`,
                  top: `${(1 - hsv.v) * 100}%`,
                  backgroundColor: safeHex,
                }}
              />
            </div>

            <div
              ref={hueRef}
              className="m3-color-hue"
              onPointerDown={onHuePointerDown}
              onPointerMove={onHuePointerMove}
            >
              <span
                className="m3-color-hue__thumb"
                style={{
                  left: `${(hsv.h / 360) * 100}%`,
                  backgroundColor: pureHueHex,
                }}
              />
            </div>

            <div className="m3-color-footer">
              <div className="m3-color-hex-wrap">
                <span className="m3-color-trigger__dot" style={{ backgroundColor: safeHex }} />
                <input
                  type="text"
                  className="m3-color-hex-input"
                  value={hexDraft}
                  maxLength={7}
                  spellCheck={false}
                  aria-label="Hex color"
                  onChange={(event) => {
                    const next = event.target.value;
                    setHexDraft(next);
                    const normalized = normalizeHex(next);
                    if (normalized) onChange(normalized);
                  }}
                  onBlur={() => setHexDraft(safeHex.toUpperCase())}
                />
              </div>
              <button
                type="button"
                className="m3-picker-foot-btn m3-picker-foot-btn--filled"
                onClick={() => setOpen(false)}
              >
                {isZh ? "确定" : "Done"}
              </button>
            </div>
          </div>,
          document.body,
        )}
    </>
  );
}
