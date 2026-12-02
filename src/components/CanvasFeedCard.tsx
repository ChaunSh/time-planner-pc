import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { formatMonthDayTime } from "../calendar/date";
import { Icon } from "./Icon";
import { M3Select } from "./M3Select";
import { useAppInfo } from "../hooks/useAppInfo";
import { usePreferences } from "../i18n";
import { errorMessage } from "../services/tauri";
import { canvasFeedApi } from "../services/canvasFeedApi";
import type { CanvasFeedStatus, CanvasFeedSyncResult } from "../types";

interface CanvasFeedCardProps {
  onSynced: (result: CanvasFeedSyncResult) => void;
}

function formatTimestamp(value: string | null | undefined, locale: string): string | null {
  if (!value) return null;
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return null;
  return formatMonthDayTime(date, locale);
}

export function CanvasFeedCard({ onSynced }: CanvasFeedCardProps) {
  const { info } = useAppInfo();
  const { language, t } = usePreferences();
  const locale = language === "zh" ? "zh-CN" : "en-US";
  const [status, setStatus] = useState<CanvasFeedStatus | null>(null);
  const [url, setUrl] = useState("");
  const [busy, setBusy] = useState(false);
  const [syncing, setSyncing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const syncingRef = useRef(false);

  const supported = info?.platform === "windows" || info?.platform === "android";

  const runSync = useCallback(
    async (quiet: boolean) => {
      if (syncingRef.current) return;
      syncingRef.current = true;
      setSyncing(true);
      if (!quiet) setError(null);
      try {
        const result = await canvasFeedApi.sync();
        const next = await canvasFeedApi.getStatus();
        setStatus(next);
        onSynced(result);
        setNotice(
          t("canvas.feedSynced", {
            inserted: result.summary.inserted,
            updated: result.summary.updated,
          }),
        );
      } catch (cause) {
        setError(`${t("canvas.feedError")} ${errorMessage(cause)}`);
      } finally {
        syncingRef.current = false;
        setSyncing(false);
      }
    },
    [onSynced, t],
  );

  useEffect(() => {
    if (!supported) return;
    let cancelled = false;
    void (async () => {
      try {
        const next = await canvasFeedApi.getStatus();
        if (!cancelled) setStatus(next);
      } catch (cause) {
        if (!cancelled) setError(errorMessage(cause));
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [supported]);

  useEffect(() => {
    if (!supported) return;
    let disposed = false;
    const stops: Array<() => void> = [];
    const register = (promise: Promise<() => void>) => {
      void promise
        .then((stop) => {
          if (disposed) stop();
          else stops.push(stop);
        })
        .catch(() => {});
    };
    register(
      listen("canvas-feed-synced", () => {
        void canvasFeedApi
          .getStatus()
          .then((next) => {
            if (!disposed) setStatus(next);
          })
          .catch(() => undefined);
      }),
    );
    register(
      listen<string>("canvas-feed-sync-failed", (event) => {
        if (!disposed) setError(`${t("canvas.feedError")} ${event.payload}`);
      }),
    );
    return () => {
      disposed = true;
      for (const stop of stops) stop();
      stops.length = 0;
    };
  }, [supported, t]);

  if (!supported) return null;

  const lastSync = formatTimestamp(status?.lastSyncedAt, locale);

  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      const next = await canvasFeedApi.saveUrl(url);
      setStatus(next);
      setUrl("");
      setNotice(t("canvas.feedSaved"));
    } catch (cause) {
      setError(`${t("canvas.feedError")} ${errorMessage(cause)}`);
    } finally {
      setBusy(false);
    }
  };

  const clear = async () => {
    if (!window.confirm(t("canvas.feedClearConfirm"))) return;
    setBusy(true);
    setError(null);
    try {
      setStatus(await canvasFeedApi.clearUrl());
      setNotice(null);
    } catch (cause) {
      setError(`${t("canvas.feedError")} ${errorMessage(cause)}`);
    } finally {
      setBusy(false);
    }
  };

  const changeRefresh = async (minutes: number) => {
    setBusy(true);
    setError(null);
    try {
      setStatus(await canvasFeedApi.setRefreshMinutes(minutes));
    } catch (cause) {
      setError(`${t("canvas.feedError")} ${errorMessage(cause)}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="canvas-feed-card">
      <div className="canvas-feed-card__head">
        <span className="settings-card__icon settings-card__icon--tertiary">
          <Icon name="shield" size={20} />
        </span>
        <div>
          <h3>{t("canvas.feedTitle")}</h3>
          <p>{t("canvas.feedBody")}</p>
        </div>
        <span className={`status-badge${status?.configured ? " status-badge--primary" : ""}`}>
          {status?.configured
            ? t("canvas.feedConfigured", { host: status.host ?? "Canvas" })
            : t("canvas.feedNotConfigured")}
        </span>
      </div>

      {!status?.secureStorageAvailable && (
        <p className="form-error">{t("canvas.feedSecureUnavailable")}</p>
      )}

      <div className="canvas-feed-card__form">
        <label className="field">
          <span>{t("canvas.feedUrl")}</span>
          <input
            type="password"
            value={url}
            onChange={(event) => setUrl(event.target.value)}
            placeholder={t("canvas.feedUrlPlaceholder")}
            autoComplete="off"
            spellCheck={false}
          />
        </label>
        <button
          className="btn btn--text"
          type="button"
          onClick={() => void save()}
          disabled={busy || syncing || url.trim().length === 0}
        >
          {t("canvas.feedSave")}
        </button>
        <button
          className="btn btn--tonal"
          type="button"
          onClick={() => void runSync(false)}
          disabled={busy || syncing || !status?.configured}
        >
          <Icon name="clock" size={17} />
          {syncing ? t("canvas.feedSyncing") : t("canvas.feedSync")}
        </button>
        {status?.configured && (
          <button
            className="btn btn--text"
            type="button"
            onClick={() => void clear()}
            disabled={busy || syncing}
          >
            {t("canvas.feedClear")}
          </button>
        )}
      </div>

      <div className="canvas-feed-card__meta">
        <span>{lastSync ? t("canvas.feedLastSync", { time: lastSync }) : t("canvas.feedNeverSynced")}</span>
        <label className="toggle-label">
          {t("canvas.feedAutoRefresh")}
          <M3Select
            compact
            value={String(status?.autoRefreshMinutes ?? 30)}
            onChange={(next) => void changeRefresh(Number(next))}
            disabled={busy || syncing || !status?.configured}
            aria-label={t("canvas.feedAutoRefresh")}
            options={[
              { value: "0", label: t("canvas.feedOff") },
              { value: "15", label: t("canvas.feedEveryMinutes", { minutes: 15 }) },
              { value: "30", label: t("canvas.feedEveryMinutes", { minutes: 30 }) },
              { value: "60", label: t("canvas.feedEveryMinutes", { minutes: 60 }) },
              { value: "120", label: t("canvas.feedEveryMinutes", { minutes: 120 }) },
            ]}
          />
        </label>
        <span className="canvas-feed-card__hint">{t("canvas.feedPasteHint")}</span>
      </div>

      {notice && (
        <div className="course-notice" role="status">
          <Icon name="check" size={18} />
          <span>{notice}</span>
          <button
            type="button"
            className="icon-button icon-button--small"
            onClick={() => setNotice(null)}
            aria-label={t("common.close")}
          >
            <Icon name="close" size={15} />
          </button>
        </div>
      )}
      {error && (
        <p className="form-error" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}
