import { Icon } from "./Icon";

interface M3SwitchProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
  label?: string;
  id?: string;
}

export function M3Switch({ checked, onChange, disabled, label, id }: M3SwitchProps) {
  return (
    <button
      id={id}
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      className={`m3-switch${checked ? " is-checked" : ""}`}
      onClick={(event) => {
        event.stopPropagation();
        if (!disabled) onChange(!checked);
      }}
    >
      <span className="m3-switch__thumb">
        {checked && <Icon name="check" size={12} />}
      </span>
    </button>
  );
}
