import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Icon } from "./Icon";
import { M3NumberInput } from "./M3NumberInput";
import { M3Switch } from "./M3Switch";
import { useAppInfo } from "../hooks/useAppInfo";
import { usePreferences } from "../i18n";
import { errorMessage } from "../services/tauri";
import { winApi } from "../services/windowsApi";
import type {
  MailAuthStatus,
  MailCacheStats,
  MailConfig,
  MailRetention,
  MailServiceStatus,
  MailSyncResult,
  MailSyncStatus,
} from "../types";

const emptyConfig: MailConfig = {
  clientId: "",
  tenant: "",
  redirectUri: "http://localhost:53682/",
  emailRetentionDays: 30,
  rawAiRetentionDays: 30,
  automaticCleanup: true,
  syncIntervalMinutes: 15,
};

export function MailSettingsCard() {
  const { info } = useAppInfo();
  const { t } = usePreferences();
  const [status, setStatus] = useState<MailServiceStatus>({ running: false });
  const [config, setConfig] = useState<MailConfig>(emptyConfig);
  const [auth, setAuth] = useState<MailAuthStatus | null>(null);
  const [retention, setRetention] = useState<MailRetention | null>(null);
  const [cacheStats, setCacheStats] = useState<MailCacheStats | null>(null);
  const [syncStatus, setSyncStatus] = useState<MailSyncStatus | null>(null);
  const [syncResult, setSyncResult] = useState<MailSyncResult | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const mountedRef = useRef(true);

  const load = useCallback(async (): Promise<boolean> => {
    try {
      const nextStatus = await winApi.mailServiceStatus();
      if (!mountedRef.current) return false;
      setStatus(nextStatus);
      if (!nextStatus.running) return false;
      const [configRes, authRes, retentionRes, cacheRes, syncRes] =
        await Promise.allSettled([
          winApi.mailServiceCall<MailConfig>("get_config"),
          winApi.mailServiceCall<MailAuthStatus>("auth_status"),
          winApi.mailServiceCall<MailRetention>("get_retention"),
          winApi.mailServiceCall<MailCacheStats>("cache_stats"),
          winApi.mailServiceCall<MailSyncStatus>("get_sync_status"),
        ]);
      if (!mountedRef.current) return true;
      if (configRes.status === "fulfilled") setConfig(configRes.value);
      if (authRes.status === "fulfilled") setAuth(authRes.value);
      if (retentionRes.status === "fulfilled") setRetention(retentionRes.value);
      if (cacheRes.status === "fulfilled") setCacheStats(cacheRes.value);
      if (syncRes.status === "fulfilled") setSyncStatus(syncRes.value);
      const firstError = [configRes, authRes, retentionRes, cacheRes, syncRes].find(
        (item): item is PromiseRejectedResult => item.status === "rejected",
      );
      if (firstError) {
        setError(errorMessage(firstError.reason));
      } else {
        setError(null);
      }
      return true;
    } catch (cause) {
      if (mountedRef.current) setError(errorMessage(cause));
      return false;
    }
  }, []);

  useEffect(() => {
    mountedRef.current = true;
    if (info?.platform !== "windows") return;
    let disposed = false;
    let retryTimer: ReturnType<typeof setTimeout> | undefined;
    let unlisten: (() => void) | undefined;

    const loadWithBootRetry = async (remainingAttempts: number) => {
      const running = await load();
      if (disposed || running || remainingAttempts <= 0) return;
      retryTimer = setTimeout(() => {
        void loadWithBootRetry(remainingAttempts - 1);
      }, 700);
    };

    void loadWithBootRetry(6);
    void listen("mail-service-started", () => {
      if (!disposed) void load();
    })
      .then((stop) => {
        if (disposed) stop();
        else unlisten = stop;
      })
      .catch(() => {});

    return () => {
      disposed = true;
      mountedRef.current = false;
      if (retryTimer) clearTimeout(retryTimer);
      unlisten?.();
    };
  }, [info?.platform, load]);

  if (info?.platform !== "windows") return null;

  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await action();
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  };

  const start = () =>
    run(async () => {
      await winApi.startMailService();
      await load();
      setNotice(t("settings.mailStarted"));
    });

  const stop = () =>
    run(async () => {
      await winApi.stopMailService();
      setStatus({ running: false });
      setAuth(null);
      setNotice(t("settings.mailStopped"));
    });

  const saveConfig = () =>
    run(async () => {
      const saved = await winApi.mailServiceCall<MailConfig>("set_config", {
        clientId: config.clientId,
        tenant: config.tenant,
        redirectUri: config.redirectUri,
      });
      setConfig(saved);
      setAuth(await winApi.mailServiceCall<MailAuthStatus>("auth_status"));
      setNotice(t("settings.mailConfigSaved"));
    });

  const saveRetention = () =>
    run(async () => {
      const saved = await winApi.mailServiceCall<MailRetention>("set_retention", {
        emailRetentionDays: retention?.emailRetentionDays ?? 30,
        rawAiRetentionDays: retention?.rawAiRetentionDays ?? 30,
        automaticCleanup: retention?.automaticCleanup ?? true,
      });
      setRetention(saved);
      setNotice(t("settings.mailRetentionSaved"));
    });

  const cleanup = () =>
    run(async () => {
      await winApi.mailServiceCall("cleanup");
      const aiCleanup = await winApi.cleanupAiData(retention?.rawAiRetentionDays ?? 30);
      setCacheStats(await winApi.mailServiceCall<MailCacheStats>("cache_stats"));
      setNotice(
        t("settings.mailCleanupDoneWithAi", {
          suggestions: aiCleanup.deletedSuggestions,
          runs: aiCleanup.deletedRuns,
        }),
      );
    });

  const clearCache = () => {
    if (!window.confirm(t("settings.mailClearCacheConfirm"))) return;
    void run(async () => {
      await winApi.mailServiceCall("clear_cache");
      setSyncResult(null);
      setCacheStats(await winApi.mailServiceCall<MailCacheStats>("cache_stats"));
      setNotice(t("settings.mailClearCacheDone"));
    });
  };

  const saveSyncInterval = () =>
    run(async () => {
      const status = await winApi.mailServiceCall<MailSyncStatus>("set_sync_interval", {
        intervalMinutes: config.syncIntervalMinutes,
      });
      setSyncStatus(status);
      setConfig({ ...config, syncIntervalMinutes: status.intervalMinutes });
      setNotice(t("settings.mailSyncIntervalSaved"));
    });

  const refreshAuth = () =>
    run(async () => {
      setAuth(await winApi.mailServiceCall<MailAuthStatus>("auth_status"));
    });

  const signIn = () =>
    run(async () => {
      const device = await winApi.mailServiceCall<{
        started: boolean;
        inProgress: boolean;
        userCode?: string;
        verificationUrl?: string;
      }>("start_auth");
      if (device.verificationUrl) {
        void winApi.openExternalUrl(device.verificationUrl).catch(() => {
          // The URL and code remain visible as a fallback.
        });
      }
      setAuth({
        configured: true,
        authenticated: false,
        inProgress: true,
        userCode: device.userCode ?? null,
        verificationUrl: device.verificationUrl ?? null,
        message: t("settings.mailSignInStarted"),
      });
      setNotice(null);
    });

  const signOut = () =>
    run(async () => {
      await winApi.mailServiceCall("sign_out");
      setSyncResult(null);
      await refreshAuth();
      setNotice(t("settings.mailSignedOutNotice"));
    });

  const fetchMail = () =>
    run(async () => {
      const result = await winApi.mailServiceCall<MailSyncResult>("sync_now");
      setSyncResult(result);
      setCacheStats(await winApi.mailServiceCall<MailCacheStats>("cache_stats"));
      setNotice(t("settings.mailFetched", { count: result.fetched }));
    });

  return (
    <section className="settings-card settings-card--wide">
      <div className="settings-card__head">
        <span className="settings-card__icon settings-card__icon--secondary">
          <Icon name="mail" size={20} />
        </span>
        <div>
          <h2>{t("settings.mailTitle")}</h2>
          <p>{t("settings.mailBody")}</p>
        </div>
        <span className={`status-badge${status.running ? " status-badge--primary" : ""}`}>
          {status.running ? t("settings.mailRunning") : t("settings.mailNotRunning")}
        </span>
      </div>

      <div className="mail-service-row">
        <div>
          <strong>{t("settings.mailServiceVersion")}</strong>
          <p>
            {status.health
              ? `${status.health.serviceVersion} · protocol ${status.health.protocolVersion}`
              : t("settings.mailServiceStopped")}
          </p>
        </div>
        <button className="btn btn--tonal btn--compact" type="button" onClick={() => void start()} disabled={busy || status.running}>
          {t("settings.mailStart")}
        </button>
        <button className="btn btn--text btn--compact" type="button" onClick={() => void stop()} disabled={busy || !status.running}>
          {t("settings.mailStop")}
        </button>
      </div>

      {status.running && (
        <>
          <div className="mail-auth-box">
            <Icon name="shield" size={16} />
            <div>
              <strong>
                {auth?.authenticated ? t("settings.mailSignedIn") : t("settings.mailSignedOut")}
              </strong>
              <p>{auth?.message ?? t("settings.mailAuthUnknown")}</p>
              {auth?.account && <p>{auth.account}</p>}
              {auth?.userCode && !auth.authenticated && (
                <div className="mail-device-code">
                  <span>{t("settings.mailDeviceCode")}</span>
                  <strong>{auth.userCode}</strong>
                  {auth.verificationUrl && (
                    <button
                      className="btn btn--text btn--compact"
                      type="button"
                      onClick={() => void winApi.openExternalUrl(auth.verificationUrl!).catch((cause) => setError(errorMessage(cause)))}
                    >
                      {t("settings.mailOpenSignIn")}
                    </button>
                  )}
                </div>
              )}
            </div>
            <div className="mail-auth-actions">
              {auth?.authenticated ? (
                <>
                  <button className="btn btn--tonal btn--compact" type="button" onClick={() => void fetchMail()} disabled={busy}>
                    {t("settings.mailFetch")}
                  </button>
                  <button className="btn btn--text btn--compact" type="button" onClick={() => void signOut()} disabled={busy}>
                    {t("settings.mailSignOut")}
                  </button>
                </>
              ) : (
                <>
                  <button className="btn btn--filled btn--compact" type="button" onClick={() => void signIn()} disabled={busy}>
                    {t("settings.mailSignIn")}
                  </button>
                  <button className="btn btn--text btn--compact" type="button" onClick={() => void refreshAuth()} disabled={busy}>
                    {t("settings.mailRefreshAuth")}
                  </button>
                </>
              )}
            </div>
          </div>

          {syncResult && (
            <div className="mail-preview">
              <div className="mail-preview__head">
                <strong>{t("settings.mailRecent", { mailbox: syncResult.mailbox })}</strong>
                <span>{syncResult.message}</span>
              </div>
              {syncResult.messages.length === 0 ? (
                <p className="rail-muted">{t("settings.mailNoMessages")}</p>
              ) : (
                syncResult.messages.map((message) => (
                  <div key={message.uid} className="mail-preview-row">
                    <strong>{message.subject || t("settings.mailNoSubject")}</strong>
                    <span>{message.from}</span>
                    <small>{message.date ? new Date(message.date).toLocaleString() : ""}</small>
                  </div>
                ))
              )}
            </div>
          )}

          <h3 className="settings-subheading">{t("settings.mailAccount")}</h3>
          <div className="mail-config-grid">
            <label className="field">
              <span>{t("settings.mailClientId")}</span>
              <input
                value={config.clientId}
                onChange={(event) => setConfig({ ...config, clientId: event.target.value })}
                spellCheck={false}
              />
            </label>
            <label className="field">
              <span>{t("settings.mailTenant")}</span>
              <input
                value={config.tenant}
                onChange={(event) => setConfig({ ...config, tenant: event.target.value })}
                placeholder="contoso.onmicrosoft.com or tenant ID"
                spellCheck={false}
              />
            </label>
            <label className="field">
              <span>{t("settings.mailRedirect")}</span>
              <input
                value={config.redirectUri}
                onChange={(event) => setConfig({ ...config, redirectUri: event.target.value })}
                spellCheck={false}
              />
            </label>
          </div>
          <p className="rail-muted">{t("settings.mailTenantHint")}</p>
          <button
            className="btn btn--tonal btn--compact"
            type="button"
            onClick={() => void saveConfig()}
            disabled={busy || !config.clientId.trim() || !config.tenant.trim()}
          >
            {t("settings.mailSaveConfig")}
          </button>

          <h3 className="settings-subheading">{t("settings.mailRetention")}</h3>
          <div className="mail-retention-grid">
            <label className="field">
              <span>{t("settings.mailEmailDays")}</span>
              <M3NumberInput
                min={1}
                max={3650}
                value={retention?.emailRetentionDays ?? 30}
                onValueChange={(next) =>
                  setRetention({
                    ...(retention ?? { emailRetentionDays: 30, rawAiRetentionDays: 30, automaticCleanup: true }),
                    emailRetentionDays: Number(next),
                  })
                }
              />
            </label>
            <label className="field">
              <span>{t("settings.mailAiDays")}</span>
              <M3NumberInput
                min={1}
                max={3650}
                value={retention?.rawAiRetentionDays ?? 30}
                onValueChange={(next) =>
                  setRetention({
                    ...(retention ?? { emailRetentionDays: 30, rawAiRetentionDays: 30, automaticCleanup: true }),
                    rawAiRetentionDays: Number(next),
                  })
                }
              />
            </label>
            <div
              className="mail-toggle switch-inline-row"
              onClick={() =>
                setRetention({
                  ...(retention ?? { emailRetentionDays: 30, rawAiRetentionDays: 30, automaticCleanup: true }),
                  automaticCleanup: !(retention?.automaticCleanup ?? true),
                })
              }
            >
              <span>{t("settings.mailAutoCleanup")}</span>
              <M3Switch
                checked={retention?.automaticCleanup ?? true}
                label={t("settings.mailAutoCleanup")}
                onChange={(checked) =>
                  setRetention({
                    ...(retention ?? { emailRetentionDays: 30, rawAiRetentionDays: 30, automaticCleanup: true }),
                    automaticCleanup: checked,
                  })
                }
              />
            </div>
          </div>
          <div className="mail-retention-actions">
            <button className="btn btn--tonal btn--compact" type="button" onClick={() => void saveRetention()} disabled={busy}>
              {t("settings.mailSaveRetention")}
            </button>
            <button className="btn btn--text btn--compact" type="button" onClick={() => void cleanup()} disabled={busy}>
              {t("settings.mailCleanup")}
            </button>
            <button className="btn btn--text btn--compact" type="button" onClick={clearCache} disabled={busy}>
              {t("settings.mailClearCache")}
            </button>
          </div>
          <p className="rail-muted mail-cache-stats">
            {t("settings.mailCacheStats", { count: cacheStats?.cachedEmails ?? 0 })}
            {cacheStats?.lastSyncAt
              ? ` · ${t("settings.mailCacheLastSync", { time: new Date(cacheStats.lastSyncAt).toLocaleString() })}`
              : ""}
            {cacheStats?.lastCleanupAt
              ? ` · ${t("settings.mailCacheLastCleanup", { time: new Date(cacheStats.lastCleanupAt).toLocaleString() })}`
              : ""}
            {cacheStats?.nextCleanupAt
              ? ` · ${t("settings.mailCacheNextCleanup", { time: new Date(cacheStats.nextCleanupAt).toLocaleString() })}`
              : ""}
          </p>

          <div className="mail-sync-row">
            <label className="field field--narrow">
              <span>{t("settings.mailSyncInterval")}</span>
              <M3NumberInput
                min={1}
                max={1440}
                value={config.syncIntervalMinutes}
                onValueChange={(next) =>
                  setConfig({ ...config, syncIntervalMinutes: Number(next) })
                }
              />
            </label>
            <button className="btn btn--tonal btn--compact" type="button" onClick={() => void saveSyncInterval()} disabled={busy}>
              {t("settings.mailSaveSyncInterval")}
            </button>
            <span className="rail-muted">
              {syncStatus?.nextSyncAt
                ? t("settings.mailNextSync", {
                    time: new Date(syncStatus.nextSyncAt).toLocaleString(),
                  })
                : t("settings.mailSyncIdle")}
            </span>
          </div>
        </>
      )}

      {notice && <p className="form-success">{notice}</p>}
      {error && (
        <p className="form-error" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}
