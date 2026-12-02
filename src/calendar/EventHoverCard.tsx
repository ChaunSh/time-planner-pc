import { createPortal } from "react-dom";
import { Icon } from "../components/Icon";
import { platformOpenExternalUrl } from "@platform";
import { usePreferences } from "../i18n";
import type { CalendarEvent } from "../types";
import { formatDayHeading, formatTime, parseEventDate } from "./date";

const typeKeys = {
  personal: "calendar.typePersonal",
  activity: "calendar.typeActivity",
  course: "calendar.typeCourse",
  deadline: "calendar.typeDeadline",
  exam: "calendar.typeExam",
  holiday: "calendar.typeHoliday",
  special: "calendar.typeSpecial",
} as const;

interface EventHoverCardProps {
  event: CalendarEvent;
  anchor: DOMRect;
  locale: string;
  onMouseEnter?: () => void;
  onMouseLeave?: () => void;
}

export function EventHoverCard({
  event,
  anchor,
  locale,
  onMouseEnter,
  onMouseLeave,
}: EventHoverCardProps) {
  const { t } = usePreferences();
  if (typeof document === "undefined") return null;

  const width = 320;
  const gap = 6;
  const left =
    anchor.right + gap + width > window.innerWidth - 12
      ? Math.max(12, anchor.left - width - gap)
      : anchor.right + gap;
  const top = Math.max(12, Math.min(anchor.top, window.innerHeight - (event.url ? 290 : 250)));
  const start = parseEventDate(event.startAt);
  const end = parseEventDate(event.endAt);
  const time = event.allDay
    ? t("calendar.allDay")
    : `${formatTime(start, locale)}–${formatTime(end, locale)}`;
  const date = formatDayHeading(start, locale);

  return createPortal(
    <aside
      className={`event-hover-card event-hover-card--${event.eventType}`}
      style={{ left, top, width }}
      role="dialog"
      aria-label={event.title}
      onMouseEnter={onMouseEnter}
      onMouseLeave={onMouseLeave}
    >
      <div className="event-hover-card__topline">
        <span className={`event-dot event-dot--${event.eventType}`} />
        <span>{t(typeKeys[event.eventType as keyof typeof typeKeys] ?? "calendar.typePersonal")}</span>
        {event.completed && <span className="event-hover-card__done">{t("calendar.completed")}</span>}
      </div>
      <h3>{event.title}</h3>
      <p className="event-hover-card__time">
        <Icon name="clock" size={13} />
        {date} · {time}
      </p>
      {event.location && (
        <p className="event-hover-card__meta">
          <Icon name="pin" size={13} />
          {event.location}
        </p>
      )}
      {event.description && <p className="event-hover-card__description">{event.description}</p>}
      {event.url && (
        <div className="event-hover-card__footer">
          <button
            type="button"
            className="btn btn--tonal btn--compact event-hover-card__link"
            onClick={(clickEvent) => {
              clickEvent.stopPropagation();
              void platformOpenExternalUrl(event.url!);
            }}
            title={event.url}
          >
            <Icon name="external-link" size={13} />
            {t("canvas.openUrl")}
          </button>
        </div>
      )}
    </aside>,
    document.body,
  );
}
