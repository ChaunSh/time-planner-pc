import type { InputHTMLAttributes } from "react";

interface M3NumberInputProps
  extends Omit<InputHTMLAttributes<HTMLInputElement>, "type" | "onChange" | "value" | "min" | "max" | "step"> {
  value: number | string;
  onValueChange: (nextValue: string) => void;
  min?: number;
  max?: number;
  step?: number;
}

function stepPrecision(step: number): number {
  const text = String(step);
  const dot = text.indexOf(".");
  return dot >= 0 ? text.length - dot - 1 : 0;
}

export function M3NumberInput({
  value,
  onValueChange,
  min,
  max,
  step = 1,
  disabled,
  className,
  ...rest
}: M3NumberInputProps) {
  const adjust = (direction: 1 | -1) => {
    if (disabled) return;
    const parsed = typeof value === "number" ? value : Number(value);
    const base = Number.isFinite(parsed) && value !== "" ? parsed : (min ?? 0);
    const precision = stepPrecision(step);
    let next = Number((base + direction * step).toFixed(precision));
    if (min !== undefined && next < min) next = min;
    if (max !== undefined && next > max) next = max;
    onValueChange(String(next));
  };

  return (
    <span className={`m3-number-field${className ? ` ${className}` : ""}`}>
      <input
        {...rest}
        type="number"
        min={min}
        max={max}
        step={step}
        value={value}
        disabled={disabled}
        onChange={(event) => onValueChange(event.target.value)}
      />
      <span className="m3-number-steppers" aria-hidden={disabled ? "true" : undefined}>
        <button
          type="button"
          className="m3-number-step-btn"
          tabIndex={-1}
          disabled={disabled}
          aria-label="Increase value"
          onClick={() => adjust(1)}
        >
          <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
            <path d="m6 15 6-6 6 6" />
          </svg>
        </button>
        <button
          type="button"
          className="m3-number-step-btn"
          tabIndex={-1}
          disabled={disabled}
          aria-label="Decrease value"
          onClick={() => adjust(-1)}
        >
          <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
            <path d="m6 9 6 6 6-6" />
          </svg>
        </button>
      </span>
    </span>
  );
}
