import { Icon, type IconName } from "./Icon";

interface EmptyStateProps {
  icon: IconName;
  title: string;
  description: string;
  actionLabel?: string;
  onAction?: () => void;
  secondaryLabel?: string;
  onSecondary?: () => void;
}

export function EmptyState({
  icon,
  title,
  description,
  actionLabel,
  onAction,
  secondaryLabel,
  onSecondary,
}: EmptyStateProps) {
  return (
    <div className="empty-state">
      <span className="empty-state__icon">
        <Icon name={icon} size={28} />
      </span>
      <div>
        <h3>{title}</h3>
        <p>{description}</p>
      </div>
      {(actionLabel || secondaryLabel) && (
        <div className="empty-state__actions">
          {actionLabel && onAction && (
            <button className="btn btn--filled" type="button" onClick={onAction}>
              <Icon name="plus" size={18} />
              {actionLabel}
            </button>
          )}
          {secondaryLabel && onSecondary && (
            <button className="btn btn--text" type="button" onClick={onSecondary}>
              {secondaryLabel}
              <Icon name="arrow-right" size={17} />
            </button>
          )}
        </div>
      )}
    </div>
  );
}
