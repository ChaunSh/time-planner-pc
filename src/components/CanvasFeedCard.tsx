import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Icon } from "./Icon";
import { useAppInfo } from "../hooks/useAppInfo";
import { usePreferences } from "../i18n";
import { errorMessage } from "../services/tauri";
import { winApi } from "../services/windowsApi";
import type { CanvasFeedStatus, CanvasFeedSyncResult } from "../types";

interface CanvasFeedCardProps {
  onSynced: (result: CanvasFeedSyncResult) => void;
}

function formatTimestamp(value: string | null | undefined, locale: string): string | null {
  if (!value) return null;
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return null;
  return new Intl.DateTimeFormat(locale, {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(date);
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

  const runSync = useCallback(
    async (quiet: boolean) => {
      if (syncingRef.current) return;
      syncingRef.current = true;
      setSyncing(true);
      if (!quiet) setError(null);
      try {
        const result = await winApi.syncCanvasFeed();
        const next = await winApi.getCanvasFeedStatus();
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
    if (info?.platform !== "windows") return;
    let cancelled = false;
    void (async () => {
      try {
        const next = await winApi.getCanvasFeedStatus();
        if (!cancelled) setStatus(next);
      } catch (cause) {
        if (!cancelled) setError(errorMessage(cause));
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [info?.platform]);

  useEffect(() => {
    if (info?.platform !== "windows") return;
    let stops: Array<() => void> = [];
    void listen("canvas-feed-synced", () => {
      void winApi.getCanvasFeedStatus().then(setStatus).catch(() => undefined);
    }).then((stop) => stops.push(stop));
    void listen<string>("canvas-feed-sync-failed", (event) => {
      setError(`${t("canvas.feedError")} ${event.payload}`);
    }).then((stop) => stops.push(stop));
    return () => {
      stops.forEach((stop) => stop());
      stops = [];
    };
  }, [info?.platform, t]);

  if (info?.platform !== "windows") return null;

  const lastSync = formatTimestamp(status?.lastSyncedAt, locale);

  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      const next = await winApi.saveCanvasFeedUrl(url);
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
      setStatus(await winApi.clearCanvasFeedUrl());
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
      setStatus(await winApi.setCanvasFeedRefreshMinutes(minutes));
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
          <select
            value={status?.autoRefreshMinutes ?? 30}
            onChange={(event) => void changeRefresh(Number(event.target.value))}
            disabled={busy || syncing || !status?.configured}
          >
            <option value={0}>{t("canvas.feedOff")}</option>
            <option value={15}>{t("canvas.feedEveryMinutes", { minutes: 15 })}</option>
            <option value={30}>{t("canvas.feedEveryMinutes", { minutes: 30 })}</option>
            <option value={60}>{t("canvas.feedEveryMinutes", { minutes: 60 })}</option>
            <option value={120}>{t("canvas.feedEveryMinutes", { minutes: 120 })}</option>
          </select>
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
