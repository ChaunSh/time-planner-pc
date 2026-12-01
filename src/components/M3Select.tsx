import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Icon } from "./Icon";

export interface M3SelectOption {
  value: string;
  label: string;
  disabled?: boolean;
}

interface M3SelectProps {
  value: string;
  onChange: (nextValue: string) => void;
  options: M3SelectOption[];
  disabled?: boolean;
  compact?: boolean;
  placeholder?: string;
  className?: string;
  "aria-label"?: string;
}

export function M3Select({
  value,
  onChange,
  options,
  disabled = false,
  compact = false,
  placeholder = "",
  className,
  "aria-label": ariaLabel,
}: M3SelectProps) {
  const triggerRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const [rect, setRect] = useState<{ top: number; left: number; width: number } | null>(null);

  const selectedOption = useMemo(
    () => options.find((opt) => opt.value === value) ?? null,
    [options, value],
  );

  const updatePosition = useCallback(() => {
    const el = triggerRef.current;
    if (!el) return;
    const box = el.getBoundingClientRect();
    const menuWidth = Math.max(box.width, 160);
    const estHeight = Math.min(280, options.length * 38 + 14);
    const gap = 6;
    const spaceBelow = window.innerHeight - box.bottom - gap;
    const spaceAbove = box.top - gap;
    const top =
      spaceBelow >= estHeight || spaceBelow >= spaceAbove
        ? Math.min(box.bottom + gap, Math.max(12, window.innerHeight - estHeight - 12))
        : Math.max(12, box.top - estHeight - gap);
    const left = Math.max(12, Math.min(box.left, window.innerWidth - menuWidth - 12));
    setRect({ top, left, width: menuWidth });
  }, [options.length]);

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
    const frame = window.requestAnimationFrame(() => {
      menuRef.current?.querySelector<HTMLElement>(".is-selected")?.scrollIntoView({ block: "nearest" });
    });
    const onPointerDown = (event: MouseEvent) => {
      const target = event.target as Node;
      if (triggerRef.current?.contains(target) || menuRef.current?.contains(target)) return;
      setOpen(false);
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        setOpen(false);
        triggerRef.current?.focus();
      } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        const enabled = options.filter((o) => !o.disabled);
        if (enabled.length === 0) return;
        const currentIdx = enabled.findIndex((o) => o.value === value);
        const delta = event.key === "ArrowDown" ? 1 : -1;
        const nextIdx = (currentIdx + delta + enabled.length) % enabled.length;
        onChange(enabled[nextIdx].value);
      } else if (event.key === "Enter") {
        event.preventDefault();
        setOpen(false);
      }
    };
    document.addEventListener("mousedown", onPointerDown);
    document.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.cancelAnimationFrame(frame);
      document.removeEventListener("mousedown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown, true);
    };
  }, [open, options, value, onChange]);

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        disabled={disabled}
        role="combobox"
        aria-expanded={open}
        aria-haspopup="listbox"
        aria-label={ariaLabel}
        className={`m3-select-trigger${compact ? " is-compact" : ""}${open ? " is-open" : ""}${className ? ` ${className}` : ""}`}
        onClick={() => {
          if (!disabled) setOpen((prev) => !prev);
        }}
      >
        <span className="m3-select-trigger__text">{selectedOption?.label ?? placeholder}</span>
        <span className="m3-select-trigger__chevron" aria-hidden="true">
          <svg
            width="15"
            height="15"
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
        rect &&
        createPortal(
          <div
            ref={menuRef}
            className="m3-select-menu"
            role="listbox"
            style={{ top: rect.top, left: rect.left, width: rect.width }}
          >
            {options.map((opt) => {
              const selected = opt.value === value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  role="option"
                  aria-selected={selected}
                  disabled={opt.disabled}
                  className={`m3-select-option${selected ? " is-selected" : ""}`}
                  onClick={() => {
                    onChange(opt.value);
                    setOpen(false);
                    triggerRef.current?.focus();
                  }}
                >
                  <span>{opt.label}</span>
                  {selected && <Icon name="check" size={14} />}
                </button>
              );
            })}
          </div>,
          document.body,
        )}
    </>
  );
}
