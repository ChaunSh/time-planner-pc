import { useEffect, useState } from "react";
import { Icon } from "./Icon";
import { useAppInfo } from "../hooks/useAppInfo";
import { usePreferences } from "../i18n";
import { api, errorMessage } from "../services/tauri";
import type { DeviceIdentity, LanDiscovery, LanPeer, LanServerInfo } from "../types";

function formatTime(value: string | null | undefined): string {
  if (!value) return "";
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString();
}

export function LanSettingsCard() {
  const { info } = useAppInfo();
  const { t } = usePreferences();
  const lanSupported = info?.platform === "windows" || info?.platform === "android";
  const [identity, setIdentity] = useState<DeviceIdentity | null>(null);
  const [deviceName, setDeviceName] = useState("");
  const [server, setServer] = useState<LanServerInfo | null>(null);
  const [peers, setPeers] = useState<LanPeer[]>([]);
  const [discovered, setDiscovered] = useState<LanDiscovery[]>([]);
  const [address, setAddress] = useState("");
  const [port, setPort] = useState("47654");
  const [code, setCode] = useState("");
  const [fingerprint, setFingerprint] = useState("");
  const [busy, setBusy] = useState(false);
  const [discovering, setDiscovering] = useState(false);
  const [syncingPeer, setSyncingPeer] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const load = async () => {
    try {
      const [nextIdentity, nextPeers, nextServer] = await Promise.all([
        api.deviceIdentity(),
        api.listLanPeers(),
        api.lanServerStatus(),
      ]);
      setIdentity(nextIdentity);
      setDeviceName(nextIdentity.name);
      setPeers(nextPeers);
      setServer(nextServer);
    } catch (cause) {
      setError(errorMessage(cause));
    }
  };

  useEffect(() => {
    if (!lanSupported) return;
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [lanSupported]);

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
    setAddress(peer.address);
    setPort(String(peer.port));
    setFingerprint(peer.fingerprint);
  };

  const pair = () =>
    run(async () => {
      await api.pairLanDevice({
        address: address.trim(),
        port: Number(port),
        code: code.trim(),
        fingerprint: fingerprint.trim(),
      });
      setCode("");
      setFingerprint("");
      setPeers(await api.listLanPeers());
      setNotice(t("settings.lanPaired"));
    });

  const sync = async (peer: LanPeer) => {
    setSyncingPeer(peer.id);
    setError(null);
    try {
      const result = await api.syncLanPeer(peer.id);
      setPeers(await api.listLanPeers());
      setNotice(
        t("settings.lanSyncDone", {
          inserted: result.summary.inserted,
          updated: result.summary.updated,
          deleted: result.summary.deleted,
        }),
      );
    } catch (cause) {
      setError(errorMessage(cause));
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
          <h2>{t("settings.lanTitle")}</h2>
          <p>{t("settings.lanBody")}</p>
        </div>
        <span className={`status-badge${server ? " status-badge--primary" : ""}`}>
          {server ? t("settings.lanRunning") : t("settings.lanNotRunning")}
        </span>
      </div>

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
              <div className="lan-pairing-code">
                <span>{t("settings.lanPairingCode")}</span>
                <strong>{server.pairingCode}</strong>
                <small>{t("settings.lanCodeHint", { time: formatTime(server.expiresAt) })}</small>
              </div>
            ) : (
              <p className="rail-muted">{t("settings.lanCodeUsed")}</p>
            )}
            <button className="btn btn--text btn--compact" type="button" onClick={() => void stop()} disabled={busy}>
              {t("settings.lanStop")}
            </button>
          </>
        ) : (
          <button className="btn btn--filled" type="button" onClick={() => void start()} disabled={busy}>
            <Icon name="shield" size={17} />
            {t("settings.lanStart")}
          </button>
        )}
      </div>

      <div className="lan-discovery">
        <button className="btn btn--tonal btn--compact" type="button" onClick={() => void discover()} disabled={discovering}>
          <Icon name="globe" size={15} />
          {discovering ? t("settings.lanDiscovering") : t("settings.lanDiscover")}
        </button>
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

      <div className="lan-pair-form">
        <label className="field">
          <span>{t("settings.lanPeerAddress")}</span>
          <input
            value={address}
            onChange={(event) => setAddress(event.target.value)}
            placeholder="192.168.1.20"
          />
        </label>
        <label className="field field--narrow">
          <span>{t("settings.lanPort")}</span>
          <input value={port} onChange={(event) => setPort(event.target.value)} inputMode="numeric" />
        </label>
        <label className="field field--narrow">
          <span>{t("settings.lanPairingCode")}</span>
          <input value={code} onChange={(event) => setCode(event.target.value)} maxLength={6} inputMode="numeric" />
        </label>
        <label className="field">
          <span>{t("settings.lanFingerprint")}</span>
          <input
            value={fingerprint}
            onChange={(event) => setFingerprint(event.target.value)}
            placeholder={t("settings.lanFingerprintPlaceholder")}
            spellCheck={false}
          />
        </label>
        <button
          className="btn btn--tonal"
          type="button"
          onClick={() => void pair()}
          disabled={busy || !address.trim() || code.trim().length !== 6 || !fingerprint.trim()}
        >
          {t("settings.lanPair")}
        </button>
      </div>

      <div className="lan-peer-list">
        {peers.length === 0 ? (
          <p className="rail-muted">{t("settings.lanNoPeers")}</p>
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
              <button
                className="btn btn--tonal btn--compact"
                type="button"
                onClick={() => void sync(peer)}
                disabled={syncingPeer !== null}
              >
                {syncingPeer === peer.id ? t("settings.lanSyncing") : t("settings.lanSync")}
              </button>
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
      {error && (
        <p className="form-error" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}
