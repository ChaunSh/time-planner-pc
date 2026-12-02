import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import QRCode from "qrcode";
import { Icon } from "./Icon";
import { M3Switch } from "./M3Switch";
import { useAppInfo } from "../hooks/useAppInfo";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import { platformScanPairingQr } from "@platform";
import type {
  DeviceIdentity,
  LanDiscovery,
  LanPairingQrPayload,
  LanPeer,
  LanServerInfo,
} from "../types";

function parsePairingQrPayload(raw: string): LanPairingQrPayload | null {
  try {
    const parsed = JSON.parse(raw) as Partial<LanPairingQrPayload>;
    if (
      parsed.v !== 1 ||
      !Array.isArray(parsed.a) ||
      typeof parsed.p !== "number" ||
      !Number.isInteger(parsed.p) ||
      parsed.p < 1 ||
      parsed.p > 65535 ||
      typeof parsed.c !== "string" ||
      parsed.c.trim().length !== 6 ||
      typeof parsed.f !== "string" ||
      !parsed.f.trim()
    ) {
      return null;
    }
    const addresses = parsed.a
      .filter((item): item is string => typeof item === "string" && item.trim().length > 0)
      .map((item) => item.trim());
    if (addresses.length === 0) return null;
    return {
      v: 1,
      a: addresses,
      p: parsed.p,
      c: parsed.c.trim(),
      f: parsed.f.trim(),
      n: typeof parsed.n === "string" ? parsed.n.trim() : undefined,
    };
  } catch {
    return null;
  }
}

function formatTime(value: string | null | undefined): string {
  if (!value) return "";
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString();
}

export function LanSettingsCard() {
  const { info } = useAppInfo();
  const { t } = usePreferences();
  const isWindows = info?.platform === "windows";
  const isAndroid = info?.platform === "android";
  const lanSupported = isWindows || isAndroid;
  const [identity, setIdentity] = useState<DeviceIdentity | null>(null);
  const [deviceName, setDeviceName] = useState("");
  const [server, setServer] = useState<LanServerInfo | null>(null);
  const [peers, setPeers] = useState<LanPeer[]>([]);
  const [discovered, setDiscovered] = useState<LanDiscovery[]>([]);
  const [address, setAddress] = useState("");
  const [port, setPort] = useState("47654");
  const [code, setCode] = useState("");
  const [fingerprint, setFingerprint] = useState("");
  const [fingerprintVerified, setFingerprintVerified] = useState(false);
  const [busy, setBusy] = useState(false);
  const [discovering, setDiscovering] = useState(false);
  const [scanningQr, setScanningQr] = useState(false);
  const [qrDataUrl, setQrDataUrl] = useState<string | null>(null);
  const [syncingPeer, setSyncingPeer] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [syncIssues, setSyncIssues] = useState<{ local: string[]; remote: string[] } | null>(null);
  const [pendingIssues, setPendingIssues] = useState<string[]>([]);
  const [autoSync, setAutoSync] = useState<{ enabled: boolean; lastAttempt: string; lastResult: string } | null>(null);

  useEffect(() => {
    if (!lanSupported) return;
    let cancelled = false;
    void (async () => {
      try {
        const [nextIdentity, nextPeers, nextServer, nextIssues] = await Promise.all([
          api.deviceIdentity(),
          api.listLanPeers(),
          isWindows ? api.lanServerStatus() : Promise.resolve(null),
          api.listSyncConflicts(),
        ]);
        if (cancelled) return;
        setIdentity(nextIdentity);
        setDeviceName(nextIdentity.name);
        setPeers(nextPeers);
        if (isWindows) setServer(nextServer);
        setPendingIssues(nextIssues);
      } catch (cause) {
        if (!cancelled) setError(errorMessage(cause));
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [lanSupported, isWindows]);

  useEffect(() => {
    if (info?.platform !== "android") return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    const loadStatus = () => void api.androidLanAutoStatus().then((value) => { if (!disposed) setAutoSync(value); })
      .catch((cause) => { if (!disposed) setError(errorMessage(cause)); });
    loadStatus();
    void listen("lan-auto-sync-status", loadStatus).then((stop) => { if (disposed) stop(); else unlisten = stop; })
      .catch(() => {});
    return () => { disposed = true; unlisten?.(); };
  }, [info?.platform]);

  useEffect(() => {
    if (!lanSupported) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen("lan-peers-changed", () => {
      void api.listLanPeers().then((value) => { if (!disposed) setPeers(value); }).catch(() => {});
      if (isWindows) {
        void api.lanServerStatus().then((value) => { if (!disposed) setServer(value); }).catch(() => {});
      }
    }).then((stop) => { if (disposed) stop(); else unlisten = stop; })
      .catch(() => {});
    return () => { disposed = true; unlisten?.(); };
  }, [lanSupported, isWindows]);

  useEffect(() => {
    if (!lanSupported) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen("lan-sync-conflicts", () => {
      void api.listSyncConflicts().then((issues) => { if (!disposed) setPendingIssues(issues); })
        .catch((cause) => { if (!disposed) setError(errorMessage(cause)); });
    }).then((stop) => { if (disposed) stop(); else unlisten = stop; })
      .catch((cause) => { if (!disposed) setError(errorMessage(cause)); });
    return () => { disposed = true; unlisten?.(); };
  }, [lanSupported]);

  useEffect(() => {
    if (!isWindows || !server || !server.pairingCode || server.addresses.length === 0) {
      setQrDataUrl(null);
      return;
    }
    let cancelled = false;
    const payload: LanPairingQrPayload = {
      v: 1,
      a: server.addresses,
      p: server.port,
      c: server.pairingCode,
      f: server.fingerprint,
      n: server.deviceName,
    };
    void QRCode.toDataURL(JSON.stringify(payload), {
      errorCorrectionLevel: "M",
      margin: 2,
      width: 210,
      color: { dark: "#111827", light: "#ffffff" },
    })
      .then((url) => {
        if (!cancelled) setQrDataUrl(url);
      })
      .catch(() => {
        if (!cancelled) setQrDataUrl(null);
      });
    return () => {
      cancelled = true;
    };
  }, [isWindows, server]);

  if (!lanSupported) return null;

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

  const saveName = () =>
    run(async () => {
      const updated = await api.setDeviceName(deviceName);
      setIdentity(updated);
      setDeviceName(updated.name);
      setNotice(t("settings.lanNameSaved"));
    });

  const start = () =>
    run(async () => {
      const value = await api.startLanServer();
      setServer(value);
      setNotice(t("settings.lanStarted"));
    });

  const stop = () =>
    run(async () => {
      await api.stopLanServer();
      setServer(null);
      setNotice(t("settings.lanStopped"));
    });

  const refreshCode = () =>
    run(async () => {
      setServer(await api.refreshLanPairingCode());
      setNotice(t("settings.lanCodeRefreshed"));
    });

  const discover = async () => {
    setDiscovering(true);
    setError(null);
    try {
      setDiscovered(await api.discoverLanPeers());
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setDiscovering(false);
    }
  };

  const useDiscovered = (peer: LanDiscovery) => {
    setFingerprintVerified(false);
    setAddress(peer.address);
    setPort(String(peer.port));
    setFingerprint(peer.fingerprint);
  };

  const pair = () =>
    run(async () => {
      if (!fingerprintVerified) return;
      await api.pairLanDevice({
        address: address.trim(),
        port: Number(port),
        code: code.trim(),
        fingerprint: fingerprint.trim(),
      });
      setCode("");
      setFingerprint("");
      setFingerprintVerified(false);
      setPeers(await api.listLanPeers());
      setNotice(t("settings.lanPaired"));
    });

  const scanAndPair = async () => {
    setScanningQr(true);
    setError(null);
    setNotice(null);
    try {
      const raw = await platformScanPairingQr();
      if (!raw) return;
      const payload = parsePairingQrPayload(raw);
      if (!payload) {
        setError(t("settings.lanQrInvalid"));
        return;
      }
      setAddress(payload.a[0]);
      setPort(String(payload.p));
      setCode(payload.c);
      setFingerprint(payload.f);
      setFingerprintVerified(true);

      setBusy(true);
      let paired: LanPeer | null = null;
      let lastError: unknown = null;
      for (const candidate of payload.a) {
        try {
          paired = await api.pairLanDevice({
            address: candidate,
            port: payload.p,
            code: payload.c,
            fingerprint: payload.f,
          });
          break;
        } catch (cause) {
          lastError = cause;
        }
      }
      if (!paired) {
        throw lastError ?? new Error(t("settings.lanQrInvalid"));
      }
      setCode("");
      setFingerprint("");
      setFingerprintVerified(false);
      setPeers(await api.listLanPeers());
      setNotice(t("settings.lanQrPaired", { name: paired.name || payload.n || payload.a[0] }));
      // Trigger an initial sync in the background so schedules appear immediately.
      void api
        .syncLanPeer(paired.id)
        .then(async () => {
          setPeers(await api.listLanPeers());
        })
        .catch(() => {});
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setScanningQr(false);
      setBusy(false);
    }
  };

  const sync = async (peer: LanPeer) => {
    setSyncingPeer(peer.id);
    setError(null);
    setSyncIssues(null);
    try {
      const result = await api.syncLanPeer(peer.id);
      if (result.summary.conflicts.length || result.remoteSummary.conflicts.length) {
        setSyncIssues({ local: result.summary.conflicts, remote: result.remoteSummary.conflicts });
      }
      setPeers(await api.listLanPeers());
      setNotice(
        t("settings.lanSyncDone", {
          inserted: result.summary.inserted,
          updated: result.summary.updated,
          deleted: result.summary.deleted,
        }),
      );
    } catch (cause) {
      const message = errorMessage(cause);
      setError(message.includes("LAN_SYNC_TOO_LARGE") ? t("settings.lanTooLarge") : message);
    } finally {
      setSyncingPeer(null);
    }
  };

  const remove = (peer: LanPeer) => {
    if (!window.confirm(t("settings.lanRemoveConfirm"))) return;
    void run(async () => {
      await api.removeLanPeer(peer.id);
      setPeers(await api.listLanPeers());
    });
  };

  return (
    <section className="settings-card settings-card--wide">
      <div className="settings-card__head">
        <span className="settings-card__icon settings-card__icon--tertiary">
          <Icon name="globe" size={20} />
        </span>
        <div>
          <h2>{t(isWindows ? "settings.lanAuthorityTitle" : "settings.lanClientTitle")}</h2>
          <p>{t(isWindows ? "settings.lanAuthorityBody" : "settings.lanClientBody")}</p>
        </div>
        <span className={`status-badge${isWindows && server ? " status-badge--primary" : ""}`}>
          {isWindows
            ? server ? t("settings.lanRunning") : t("settings.lanNotRunning")
            : t("settings.lanAuthority")}
        </span>
      </div>

      {autoSync && (
        <div className="ai-settings-stack" style={{ marginBottom: 14 }}>
          <div
            className="ai-settings-toggle"
            onClick={() => {
              if (busy) return;
              const enabled = !autoSync.enabled;
              void run(async () => {
                await api.setAndroidLanAutoSync(enabled);
                setAutoSync(await api.androidLanAutoStatus());
              });
            }}
          >
            <span>
              <strong>{t("settings.lanAuto")}</strong>
              <small>{t("settings.lanAutoHelp")}</small>
              {autoSync.lastAttempt && (
                <small>
                  {t("settings.lanAutoLast", {
                    time: formatTime(autoSync.lastAttempt),
                    result: t(
                      autoSync.lastResult === "success"
                        ? "settings.lanAutoSuccess"
                        : autoSync.lastResult === "conflicts"
                          ? "settings.lanAutoConflicts"
                          : "settings.lanAutoPartial",
                    ),
                  })}
                </small>
              )}
            </span>
            <M3Switch
              checked={autoSync.enabled}
              disabled={busy}
              label={t("settings.lanAuto")}
              onChange={(enabled) => {
                void run(async () => {
                  await api.setAndroidLanAutoSync(enabled);
                  setAutoSync(await api.androidLanAutoStatus());
                });
              }}
            />
          </div>
        </div>
      )}

      <div className="lan-device-row">
        <label className="field">
          <span>{t("settings.lanDeviceName")}</span>
          <input
            value={deviceName}
            onChange={(event) => setDeviceName(event.target.value)}
            maxLength={80}
          />
        </label>
        <button
          type="button"
          className="btn btn--tonal btn--compact"
          onClick={() => void saveName()}
          disabled={busy || !deviceName.trim() || deviceName === identity?.name}
        >
          {t("settings.lanSaveName")}
        </button>
        <span className="rail-muted">{identity?.id.slice(0, 8)}</span>
      </div>

      {isWindows && (
        <div className="lan-server-panel">
          {server ? (
            <>
              <div className="lan-server-grid">
                <div>
                  <span>{t("settings.lanAddresses")}</span>
                  <strong>{server.addresses.join(", ")}</strong>
                </div>
                <div>
                  <span>{t("settings.lanPort")}</span>
                  <strong>{server.port}</strong>
                </div>
                <div>
                  <span>{t("settings.lanFingerprint")}</span>
                  <code className="lan-fingerprint">{server.fingerprint}</code>
                </div>
              </div>
              {server.pairingCode ? (
                <div className="lan-pairing-layout">
                  <div className="lan-pairing-code">
                    <span>{t("settings.lanPairingCode")}</span>
                    <strong>{server.pairingCode}</strong>
                    <small>{t("settings.lanCodeHint", { time: formatTime(server.expiresAt) })}</small>
                    <small>{t("settings.lanCodeMultiHint")}</small>
                  </div>
                  {qrDataUrl && (
                    <div className="lan-qr-card">
                      <img
                        src={qrDataUrl}
                        alt={t("settings.lanQrTitle")}
                        className="lan-qr-card__img"
                        width={176}
                        height={176}
                      />
                      <strong>{t("settings.lanQrTitle")}</strong>
                      <small>{t("settings.lanQrHint")}</small>
                    </div>
                  )}
                </div>
              ) : (
                <p className="rail-muted">{t("settings.lanCodeUsed")}</p>
              )}
              <div className="mail-retention-actions">
                <button className="btn btn--tonal btn--compact" type="button" onClick={() => void refreshCode()} disabled={busy}>
                  {t("settings.lanRefreshCode")}
                </button>
                <button className="btn btn--text btn--compact" type="button" onClick={() => void stop()} disabled={busy}>
                  {t("settings.lanStop")}
                </button>
              </div>
            </>
          ) : (
            <button className="btn btn--filled" type="button" onClick={() => void start()} disabled={busy}>
              <Icon name="shield" size={17} />
              {t("settings.lanStart")}
            </button>
          )}
        </div>
      )}

      {isAndroid && (
        <div className="lan-discovery">
          <div className="lan-android-actions">
            <button
              className="btn btn--filled btn--compact"
              type="button"
              onClick={() => void scanAndPair()}
              disabled={busy || scanningQr}
            >
              <Icon name="qr-code" size={16} />
              {scanningQr ? t("settings.lanScanning") : t("settings.lanScanQr")}
            </button>
            <button
              className="btn btn--tonal btn--compact"
              type="button"
              onClick={() => void discover()}
              disabled={discovering || scanningQr}
            >
              <Icon name="globe" size={15} />
              {discovering ? t("settings.lanDiscovering") : t("settings.lanDiscover")}
            </button>
          </div>
          {discovered.length > 0 && (
            <div className="lan-discovery-list">
              {discovered.map((peer) => (
                <button
                  key={peer.deviceId}
                  type="button"
                  className="lan-discovery-row"
                  onClick={() => useDiscovered(peer)}
                >
                  <Icon name="monitor" size={16} />
                  <span>
                    <strong>{peer.deviceName}</strong>
                    <small>
                      {peer.address}:{peer.port}
                    </small>
                  </span>
                  <span className="status-badge">{t("settings.lanUse")}</span>
                </button>
              ))}
            </div>
          )}
          {!discovering && discovered.length === 0 && (
            <span className="rail-muted">{t("settings.lanNoDiscovered")}</span>
          )}
        </div>
      )}

      {isAndroid && (
        <div className="lan-pair-form">
          <label className="field">
            <span>{t("settings.lanPeerAddress")}</span>
            <input
              value={address}
              onChange={(event) => { setAddress(event.target.value); setFingerprintVerified(false); }}
              placeholder="192.168.1.20"
            />
          </label>
          <label className="field field--narrow">
            <span>{t("settings.lanPort")}</span>
            <input value={port} onChange={(event) => { setPort(event.target.value); setFingerprintVerified(false); }} inputMode="numeric" />
          </label>
          <label className="field field--narrow">
            <span>{t("settings.lanPairingCode")}</span>
            <input value={code} onChange={(event) => setCode(event.target.value)} maxLength={6} inputMode="numeric" />
          </label>
          <label className="field">
            <span>{t("settings.lanFingerprint")}</span>
            <input
              value={fingerprint}
              onChange={(event) => { setFingerprint(event.target.value); setFingerprintVerified(false); }}
              placeholder={t("settings.lanFingerprintPlaceholder")}
              spellCheck={false}
            />
          </label>
          <label className="field field--checkbox">
            <input type="checkbox" checked={fingerprintVerified} onChange={(event) => setFingerprintVerified(event.target.checked)} />
            <span>{t("settings.lanVerifyFingerprint")}</span>
          </label>
          <button
            className="btn btn--tonal"
            type="button"
            onClick={() => void pair()}
            disabled={busy || !address.trim() || code.trim().length !== 6 || !fingerprint.trim() || !fingerprintVerified}
          >
            {t("settings.lanPair")}
          </button>
        </div>
      )}

      <h3 className="settings-subheading">
        {isWindows ? t("settings.lanClients") : t("settings.lanAuthority")}
      </h3>
      <div className="lan-peer-list">
        {peers.length === 0 ? (
          <p className="rail-muted">
            {isWindows ? t("settings.lanNoPeers") : t("settings.lanNoAuthority")}
          </p>
        ) : (
          peers.map((peer) => (
            <div key={peer.id} className="lan-peer-row">
              <Icon name="monitor" size={17} />
              <div>
                <strong>{peer.name}</strong>
                <p>
                  {peer.address && peer.port ? `${peer.address}:${peer.port} · ` : ""}
                  {peer.lastSyncedAt
                    ? t("settings.lanLastSync", { time: formatTime(peer.lastSyncedAt) })
                    : t("settings.lanNeverSynced")}
                </p>
              </div>
              {isAndroid && (
                <button
                  className="btn btn--tonal btn--compact"
                  type="button"
                  onClick={() => void sync(peer)}
                  disabled={syncingPeer !== null}
                >
                  {syncingPeer === peer.id ? t("settings.lanSyncing") : t("settings.lanSync")}
                </button>
              )}
              <button
                className="icon-button icon-button--small"
                type="button"
                onClick={() => remove(peer)}
                aria-label={t("settings.lanRemove")}
              >
                <Icon name="trash" size={15} />
              </button>
            </div>
          ))
        )}
      </div>

      {notice && <p className="form-success">{notice}</p>}
      {pendingIssues.length > 0 && (
        <div className="form-error" role="status">
          <p>{t("settings.lanPendingIssues")}</p>
          <ul>{pendingIssues.map((issue, index) => <li key={index}>{issue}</li>)}</ul>
          <button type="button" className="btn btn--tonal btn--compact" onClick={() => {
            void api.clearSyncConflicts(pendingIssues).then(setPendingIssues).catch((cause) => setError(errorMessage(cause)));
          }}>{t("settings.lanAcknowledgeIssues")}</button>
        </div>
      )}
      {syncIssues && (
        <div className="form-error" role="status">
          <p>{t("settings.lanSyncIssues")}</p>
          {syncIssues.local.length > 0 && <><strong>{t("settings.lanLocalIssues")}</strong><ul>{syncIssues.local.map((issue, index) => <li key={index}>{issue}</li>)}</ul></>}
          {syncIssues.remote.length > 0 && <><strong>{t("settings.lanRemoteIssues")}</strong><ul>{syncIssues.remote.map((issue, index) => <li key={index}>{issue}</li>)}</ul></>}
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
