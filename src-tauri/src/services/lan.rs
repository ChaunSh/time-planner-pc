use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::Mutex;
use std::time::Duration;

use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use axum_server::tls_rustls::RustlsConfig;
use axum_server::Handle;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use crate::database::{Database, SyncEchoIds};
#[cfg(target_os = "android")]
use crate::models::{LanDiscovery, LanPeer, LanSyncResult, PairLanInput};
#[cfg(target_os = "windows")]
use crate::models::LanServerInfo;
use crate::models::{SyncBundle, SyncMergeSummary};
use crate::services::secure_store;

const DEFAULT_PORT_START: u16 = 47654;
const PORT_ATTEMPTS: u16 = 16;
const MATERIAL_SECRET: &str = "device-identity-material";
const CODE_TTL_MINUTES: i64 = 5;
const SERVICE_TYPE: &str = "_courseplanner._tcp.local.";
const MAX_SYNC_BYTES: usize = 16 * 1024 * 1024;
const SYNC_TOO_LARGE: &str = "LAN_SYNC_TOO_LARGE";
/// Accepted clock skew for replayed sync requests.
const SYNC_CURRENCY_SECONDS: i64 = 300;
const NONCE_TTL_SECONDS: i64 = 600;

fn bounded_json<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    let bytes = serde_json::to_vec(value).map_err(|_| "Cannot encode synchronization data")?;
    if bytes.len() > MAX_SYNC_BYTES { return Err(SYNC_TOO_LARGE.into()); }
    Ok(bytes)
}

// Automatic transfers are deliberately restricted to literal private LAN addresses.
// Hostnames are left to manual synchronization (DNS may resolve outside the LAN).
#[cfg(any(target_os = "android", test))]
fn is_auto_address(address: &str) -> bool {
    let address = address.trim();
    let address = address.strip_prefix('[').and_then(|s| s.strip_suffix(']')).unwrap_or(address);
    match address.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => ip.is_private() || ip.is_link_local(),
        Ok(std::net::IpAddr::V6(ip)) => ip.is_unique_local() || ip.is_unicast_link_local(),
        Err(_) => false,
    }
}

#[cfg(any(target_os = "android", test))]
fn lan_base_url(address: &str, port: u16) -> Result<String, String> {
    let address = address.trim();
    if address.is_empty() || address.len() > 255 || port == 0 {
        return Err("A LAN address and port are required".into());
    }
    let candidate = address.strip_prefix('[').and_then(|s| s.strip_suffix(']')).unwrap_or(address);
    let host = match candidate.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V6(ip)) => format!("[{ip}]"),
        Ok(std::net::IpAddr::V4(ip)) => ip.to_string(),
        Err(_) if !address.contains(['/', '\\', '@', ':', '?', '#', '[', ']']) => address.to_string(),
        Err(_) => return Err("Invalid LAN address".into()),
    };
    let base = format!("https://{host}:{port}");
    let parsed = reqwest::Url::parse(&base).map_err(|_| "Invalid LAN address")?;
    if parsed.host().is_none() || !parsed.username().is_empty() || parsed.password().is_some()
        || parsed.path() != "/" || parsed.query().is_some() || parsed.fragment().is_some() {
        return Err("Invalid LAN address".into());
    }
    Ok(base)
}

#[cfg(any(target_os = "android", test))]
fn auto_sync_due(enabled: bool, network: bool, was_ready: bool, interval_elapsed: bool) -> bool {
    enabled && network && (!was_ready || interval_elapsed)
}

#[derive(Default)]
pub struct LanRuntime {
    #[cfg(target_os = "android")]
    outbound: tokio::sync::Mutex<()>,
    #[cfg(target_os = "windows")]
    server_lifecycle: tokio::sync::Mutex<()>,
    /// Serializes concurrent `/sync` requests from multiple Android devices so
    /// each client's merge + authoritative revision export + echo runs atomically
    /// without torn snapshots or interleaving.
    sync_gate: tokio::sync::Mutex<()>,
    pairing: Mutex<Option<PairingCode>>,
    status: Mutex<Option<LanStatus>>,
    handle: Mutex<Option<Handle<SocketAddr>>>,
    mdns: Mutex<Option<mdns_sd::ServiceDaemon>>,
    service_fullname: Mutex<Option<String>>,
    sync_nonces: Mutex<HashMap<String, DateTime<Utc>>>,
}

#[derive(Clone)]
struct LanStatus {
    port: u16,
    addresses: Vec<String>,
    fingerprint: String,
    cert_pem: String,
    device_id: String,
    device_name: String,
}

#[derive(Clone)]
struct PairingCode {
    code: String,
    expires_at: DateTime<Utc>,
    attempts: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InfoResponse {
    device_id: String,
    device_name: String,
    fingerprint: String,
    cert_pem: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PairRequest {
    code: String,
    device_id: String,
    device_name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PairResponse {
    token: String,
    peer_id: String,
    device_id: String,
    device_name: String,
    fingerprint: String,
    cert_pem: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SyncRequest {
    /// Last authority revision the client applied. `null` requests a full
    /// authoritative snapshot (first sync).
    #[serde(default)]
    since_revision: Option<i64>,
    bundle: SyncBundle,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SyncResponse {
    /// Monotonic Windows-authority revision after applying this upload.
    revision: i64,
    /// True when `bundle` is a full snapshot and the client must replace local
    /// synchronized tables instead of applying a delta.
    full: bool,
    bundle: SyncBundle,
    summary: SyncMergeSummary,
}

/// Reject requests whose timestamp is outside a narrow window. Combined with a
/// single-use nonce, an observer cannot replay a captured request body.
fn timestamp_is_fresh(value: &str, now: DateTime<Utc>) -> bool {
    DateTime::parse_from_rfc3339(value)
        .map(|value| value.with_timezone(&Utc))
        .ok()
        .is_some_and(|value| (now - value).num_seconds().abs() <= SYNC_CURRENCY_SECONDS)
}

fn valid_nonce(value: &str) -> bool {
    (16..=80).contains(&value.len())
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '-')
}

/// Record a nonce and reject reuse. Expired entries are dropped first so the
/// in-memory replay cache stays bounded.
fn accept_nonce(
    seen: &mut HashMap<String, DateTime<Utc>>,
    nonce: &str,
    now: DateTime<Utc>,
) -> bool {
    seen.retain(|_, at| (now - *at).num_seconds() <= NONCE_TTL_SECONDS);
    if !valid_nonce(nonce) || seen.contains_key(nonce) || seen.len() >= 4096 {
        return false;
    }
    seen.insert(nonce.to_string(), now);
    true
}



type ApiError = (StatusCode, Json<serde_json::Value>);

fn api_error(status: StatusCode, message: &str) -> ApiError {
    (
        status,
        Json(serde_json::json!({ "error": message })),
    )
}

fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// Append the authority's canonical rows for entities the client just uploaded.
/// This closes the window where a rejected local edit would otherwise remain on
/// the client because the delta itself did not change.
fn merge_echo_bundle(target: &mut SyncBundle, echo: SyncBundle) {
    let mut semester_ids: HashSet<String> =
        target.semesters.iter().map(|item| item.id.clone()).collect();
    for item in echo.semesters {
        if semester_ids.insert(item.id.clone()) {
            target.semesters.push(item);
        }
    }

    let mut course_ids: HashSet<String> =
        target.courses.iter().map(|item| item.id.clone()).collect();
    for item in echo.courses {
        if course_ids.insert(item.id.clone()) {
            target.courses.push(item);
        }
    }

    let mut event_ids: HashSet<String> =
        target.events.iter().map(|item| item.id.clone()).collect();
    for item in echo.events {
        if event_ids.insert(item.id.clone()) {
            target.events.push(item);
        }
    }

    let mut deadline_ids: HashSet<String> = target
        .canvas_deadlines
        .iter()
        .map(|item| item.id.clone())
        .collect();
    let mut deadline_uids: HashSet<String> = target
        .canvas_deadlines
        .iter()
        .map(|item| item.canvas_uid.clone())
        .collect();
    for item in echo.canvas_deadlines {
        if !deadline_ids.contains(&item.id) && !deadline_uids.contains(&item.canvas_uid) {
            deadline_ids.insert(item.id.clone());
            deadline_uids.insert(item.canvas_uid.clone());
            target.canvas_deadlines.push(item);
        }
    }

    let mut exception_ids: HashSet<String> = target
        .schedule_exceptions
        .iter()
        .map(|item| item.id.clone())
        .collect();
    for item in echo.schedule_exceptions {
        if exception_ids.insert(item.id.clone()) {
            target.schedule_exceptions.push(item);
        }
    }

    let mut date_ids: HashSet<String> = target
        .semester_dates
        .iter()
        .map(|item| item.id.clone())
        .collect();
    for item in echo.semester_dates {
        if date_ids.insert(item.id.clone()) {
            target.semester_dates.push(item);
        }
    }

    let mut ai_ids: HashSet<String> = target
        .ai_results
        .iter()
        .map(|item| item.id.clone())
        .collect();
    for item in echo.ai_results {
        if ai_ids.insert(item.id.clone()) {
            target.ai_results.push(item);
        }
    }

    let mut deletion_keys: HashSet<(String, String)> = target
        .deletions
        .iter()
        .map(|item| (item.entity_type.clone(), item.entity_id.clone()))
        .collect();
    for item in echo.deletions {
        if deletion_keys.insert((item.entity_type.clone(), item.entity_id.clone())) {
            target.deletions.push(item);
        }
    }
}

fn is_virtual_or_vpn_interface(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    const EXCLUDED: &[&str] = &[
        "vethernet",
        "wsl",
        "hyper-v",
        "docker",
        "vmware",
        "virtualbox",
        "vbox",
        "clash",
        "mihomo",
        "sing-box",
        "singbox",
        "wintun",
        "wireguard",
        "tailscale",
        "zerotier",
        "loopback",
        "pseudo",
        "radmin",
        "hamachi",
        "openvpn",
        "tap-",
        "tun",
        "utun",
        "vpn",
        "meta",
        "podman",
        "kube",
        "bluetooth",
        "veth",
        "br-",
    ];
    EXCLUDED.iter().any(|token| lower.contains(token)) || name.contains("蓝牙")
}

fn is_preferred_physical_lan_interface(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    const PREFERRED: &[&str] = &[
        "wi-fi",
        "wifi",
        "wlan",
        "ethernet",
        "local area connection",
        "en0",
        "en1",
        "eth",
    ];
    PREFERRED.iter().any(|token| lower.contains(token))
        || name.contains("无线")
        || name.contains("以太网")
        || name.contains("本地连接")
}

fn is_rfc1918_lan_ipv4(ip: std::net::Ipv4Addr) -> bool {
    // Strictly RFC 1918 private LAN ranges (10/8, 172.16/12, 192.168/16).
    // Automatically excludes loopback (127/8), Clash/VPN Fake-IP TUN (198.18/15),
    // APIPA link-local (169.254/16), CGNAT (100.64/10), and public IPs.
    ip.is_private()
}

fn subnet_rank(ip: std::net::Ipv4Addr) -> u8 {
    match ip.octets()[0] {
        192 => 0,
        10 => 1,
        _ => 2,
    }
}

/// Choose reachable LAN IPv4 addresses from system interfaces, excluding
/// loopback (`127.0.0.1`), VPN/Clash TUN (`198.18.0.0/15`), and virtual
/// container/WSL adapters whenever a real physical LAN address exists.
fn select_lan_ipv4_addresses(
    interfaces: &[(String, std::net::IpAddr)],
    default_ip: Option<std::net::IpAddr>,
) -> Vec<std::net::Ipv4Addr> {
    let default_v4 = match default_ip {
        Some(std::net::IpAddr::V4(v4)) if is_rfc1918_lan_ipv4(v4) => Some(v4),
        _ => None,
    };

    let mut physical: Vec<(u8, u8, u8, std::net::Ipv4Addr)> = Vec::new();
    let mut virtual_private: Vec<(u8, std::net::Ipv4Addr)> = Vec::new();

    for (name, ip) in interfaces {
        let std::net::IpAddr::V4(v4) = *ip else {
            continue;
        };
        if !is_rfc1918_lan_ipv4(v4) {
            continue;
        }
        if is_virtual_or_vpn_interface(name) {
            virtual_private.push((subnet_rank(v4), v4));
        } else {
            let iface_tier = if is_preferred_physical_lan_interface(name) { 0 } else { 1 };
            let default_tier = if default_v4 == Some(v4) { 0 } else { 1 };
            physical.push((iface_tier, default_tier, subnet_rank(v4), v4));
        }
    }

    physical.sort_by_key(|(iface_tier, default_tier, sub_rank, ip)| {
        (*iface_tier, *default_tier, *sub_rank, ip.octets())
    });

    let mut selected: Vec<std::net::Ipv4Addr> = Vec::new();
    for (_, _, _, ip) in physical {
        if !selected.contains(&ip) {
            selected.push(ip);
        }
    }

    if selected.is_empty() {
        if let Some(v4) = default_v4 {
            selected.push(v4);
        }
        virtual_private.sort_by_key(|(sub_rank, ip)| (*sub_rank, ip.octets()));
        for (_, ip) in virtual_private {
            if !selected.contains(&ip) {
                selected.push(ip);
            }
        }
    }

    selected
}

fn detected_lan_ipv4s() -> Vec<std::net::Ipv4Addr> {
    let interfaces = local_ip_address::list_afinet_netifas().unwrap_or_default();
    select_lan_ipv4_addresses(&interfaces, local_ip_address::local_ip().ok())
}

fn local_addresses() -> Vec<String> {
    detected_lan_ipv4s().into_iter().map(|ip| ip.to_string()).collect()
}

fn ensure_material() -> Result<(String, String), String> {
    if let Some(serialized) = secure_store::get_named_secret(MATERIAL_SECRET)? {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&serialized) {
            if let (Some(cert), Some(key)) = (
                value.get("cert").and_then(|value| value.as_str()),
                value.get("key").and_then(|value| value.as_str()),
            ) {
                return Ok((cert.to_string(), key.to_string()));
            }
        }
    }

    let key = rcgen::KeyPair::generate()
        .map_err(|error| format!("Cannot generate LAN identity key: {error}"))?;
    let mut names = local_addresses();
    names.push("127.0.0.1".to_string());
    names.push("localhost".to_string());
    let params = rcgen::CertificateParams::new(names)
        .map_err(|error| format!("Cannot prepare LAN certificate: {error}"))?;
    let cert = params
        .self_signed(&key)
        .map_err(|error| format!("Cannot sign LAN certificate: {error}"))?;
    let cert_pem = cert.pem();
    let key_pem = key.serialize_pem();
    let serialized = serde_json::json!({ "cert": cert_pem, "key": key_pem }).to_string();
    secure_store::set_named_secret(MATERIAL_SECRET, &serialized)?;
    Ok((cert_pem, key_pem))
}

fn fingerprint(cert_pem: &str) -> String {
    hex::encode(Sha256::digest(cert_pem.as_bytes()))
}

// Trust only the certificate the user verified during pairing. Addresses may
// change on a LAN, so hostname validation is disabled, but system roots must
// not be trusted here: that would permit another valid certificate instead.
#[cfg(any(target_os = "android", test))]
fn paired_client(cert_pem: &str, timeout: Duration) -> Result<reqwest::Client, String> {
    let certificate = reqwest::Certificate::from_pem(cert_pem.as_bytes())
        .map_err(|_| "Paired device certificate is invalid".to_string())?;
    reqwest::Client::builder()
        .tls_built_in_root_certs(false)
        .add_root_certificate(certificate)
        .danger_accept_invalid_hostnames(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(timeout)
        .build()
        .map_err(|_| "Cannot initialize LAN client".to_string())
}

fn bind_listener() -> Result<(std::net::TcpListener, u16), String> {
    for offset in 0..PORT_ATTEMPTS {
        let port = DEFAULT_PORT_START + offset;
        if let Ok(listener) = std::net::TcpListener::bind(("0.0.0.0", port)) {
            listener.set_nonblocking(true)
                .map_err(|error| format!("Cannot configure LAN listener: {error}"))?;
            return Ok((listener, port));
        }
    }
    Err("No free LAN synchronization port is available".to_string())
}

fn make_pairing_code() -> Result<PairingCode, String> {
    let raw = Uuid::new_v4().as_u128() % 1_000_000;
    Ok(PairingCode {
        code: format!("{raw:06}"),
        expires_at: Utc::now() + chrono::Duration::minutes(CODE_TTL_MINUTES),
        attempts: 0,
    })
}

async fn info_handler(State(app): State<AppHandle>) -> Result<Json<InfoResponse>, ApiError> {
    let runtime = app.state::<LanRuntime>();
    let status = runtime
        .status
        .lock()
        .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "LAN state unavailable"))?
        .clone()
        .ok_or_else(|| api_error(StatusCode::SERVICE_UNAVAILABLE, "LAN server is not running"))?;
    Ok(Json(InfoResponse {
        device_id: status.device_id,
        device_name: status.device_name,
        fingerprint: status.fingerprint,
        cert_pem: status.cert_pem,
    }))
}

async fn pair_handler(
    State(app): State<AppHandle>,
    Json(request): Json<PairRequest>,
) -> Result<Json<PairResponse>, ApiError> {
    if request.device_id.trim().is_empty()
        || request.device_id.len() > 80
        || request.device_name.trim().is_empty()
        || request.device_name.len() > 80
        || request.code.len() != 6
    {
        return Err(api_error(StatusCode::BAD_REQUEST, "Invalid pairing request"));
    }

    {
        let runtime = app.state::<LanRuntime>();
        let mut pairing = runtime
            .pairing
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "LAN state unavailable"))?;
        let session = pairing
            .as_mut()
            .ok_or_else(|| api_error(StatusCode::GONE, "Pairing code is not available"))?;
        if Utc::now() > session.expires_at {
            *pairing = None;
            return Err(api_error(StatusCode::GONE, "Pairing code has expired"));
        }
        session.attempts += 1;
        if session.attempts > 10 {
            *pairing = None;
            return Err(api_error(StatusCode::TOO_MANY_REQUESTS, "Too many pairing attempts"));
        }
        if request.code != session.code {
            return Err(api_error(StatusCode::UNAUTHORIZED, "Incorrect pairing code"));
        }
        *pairing = None;
    }

    let status = {
        let runtime = app.state::<LanRuntime>();
        runtime
            .status
            .lock()
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "LAN state unavailable"))?
            .clone()
            .ok_or_else(|| api_error(StatusCode::SERVICE_UNAVAILABLE, "LAN server is not running"))?
    };
    let token = Uuid::new_v4().to_string();
    let token_hash = hash_token(&token);
    let peer_id = request.device_id.trim().to_string();
    let peer_name = request.device_name.trim().to_string();
    tauri::async_runtime::spawn_blocking({
        let app = app.clone();
        let peer_id = peer_id.clone();
        move || {
            let db = app.state::<Database>();
            db.upsert_lan_peer(&peer_id, &peer_name, "", Some(&token_hash), None, None, None)
        }
    })
    .await
    .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "Cannot store paired device"))?
    .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "Cannot store paired device"))?;
    let _ = app.emit("lan-peers-changed", ());

    Ok(Json(PairResponse {
        token,
        peer_id,
        device_id: status.device_id,
        device_name: status.device_name,
        fingerprint: status.fingerprint,
        cert_pem: status.cert_pem,
    }))
}

async fn sync_handler(
    State(app): State<AppHandle>,
    headers: HeaderMap,
    Json(request): Json<SyncRequest>,
) -> Result<Response, ApiError> {
    let authorization = headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, "Missing sync token"))?;
    let nonce = headers
        .get("x-courseplanner-nonce")
        .and_then(|value| value.to_str().ok())
        .ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, "Missing sync nonce"))?
        .to_string();
    let timestamp = headers
        .get("x-courseplanner-timestamp")
        .and_then(|value| value.to_str().ok())
        .ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, "Missing sync timestamp"))?;
    let now = Utc::now();
    if !timestamp_is_fresh(timestamp, now) {
        return Err(api_error(StatusCode::UNAUTHORIZED, "Sync request timestamp is stale"));
    }
    let since_revision = match request.since_revision {
        Some(revision) if revision < 0 => {
            return Err(api_error(StatusCode::BAD_REQUEST, "Sync revision must not be negative"));
        }
        value => value,
    };
    DateTime::parse_from_rfc3339(&request.bundle.generated_at)
        .map_err(|_| api_error(StatusCode::BAD_REQUEST, "Invalid sync bundle timestamp"))?;
    let token_hash = hash_token(authorization);
    let bundle = request.bundle;

    let runtime = app.state::<LanRuntime>();
    let _sync_guard = runtime.sync_gate.lock().await;

    let (payload, has_conflicts) = tauri::async_runtime::spawn_blocking({
        let app = app.clone();
        move || -> Result<(Vec<u8>, bool), ApiError> {
            let db = app.state::<Database>();
            let peer = db
                .peer_by_token_hash(&token_hash)
                .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "Cannot verify sync token"))?
                .ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, "Invalid sync token"))?;

            let runtime = app.state::<LanRuntime>();
            {
                let mut nonces = runtime
                    .sync_nonces
                    .lock()
                    .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "LAN state unavailable"))?;
                if !accept_nonce(&mut nonces, &nonce, now) {
                    return Err(api_error(StatusCode::CONFLICT, "Sync request was already used"));
                }
            }

            let echo_ids = SyncEchoIds::from_bundle(&bundle);
            let mut summary = db
                .merge_sync_bundle(bundle)
                .map_err(|_| api_error(StatusCode::BAD_REQUEST, "Sync bundle could not be merged"))?;
            // Accepted client updates are normal under the authority model. Only keep
            // notices where the authority actually skipped or kept its own value.
            summary
                .conflicts
                .retain(|message| !message.contains("replaced by newer incoming version"));
            let has_conflicts = !summary.conflicts.is_empty();

            // A cursor beyond this authority (for example after the authority database
            // was reset) cannot be trusted for a delta; return a full snapshot instead.
            let current_revision = db
                .sync_revision()
                .map_err(|error| api_error(StatusCode::INTERNAL_SERVER_ERROR, &error))?;
            let effective_since = match since_revision {
                Some(value) if value >= 0 && value <= current_revision => Some(value),
                _ => None,
            };
            let (revision, mut response) = db
                .export_authoritative_bundle(effective_since)
                .map_err(|error| api_error(StatusCode::BAD_REQUEST, &error))?;
            if effective_since.is_some() && !echo_ids.is_empty() {
                let echo = db
                    .export_sync_rows_for_ids(&echo_ids)
                    .map_err(|error| api_error(StatusCode::INTERNAL_SERVER_ERROR, &error))?;
                merge_echo_bundle(&mut response, echo);
            }
            let payload = bounded_json(&SyncResponse {
                revision,
                full: effective_since.is_none(),
                bundle: response,
                summary,
            })
            .map_err(|_| api_error(StatusCode::PAYLOAD_TOO_LARGE, SYNC_TOO_LARGE))?;
            db.touch_lan_peer(&peer.id, &Utc::now().to_rfc3339())
                .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "Cannot record sync"))?;
            Ok((payload, has_conflicts))
        }
    })
    .await
    .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "LAN sync task failed"))??;

    let _ = crate::services::android_widget::notify_schedule_change();
    let _ = app.emit("schedule-synced", ());
    let _ = app.emit("workspace-data-updated", ());
    if has_conflicts {
        let _ = app.emit("lan-sync-conflicts", ());
    }
    let _ = app.emit("lan-peers-changed", ());
    Ok(([(axum::http::header::CONTENT_TYPE, "application/json")], payload).into_response())
}

#[cfg(target_os = "windows")]
pub async fn start_server(
    app: AppHandle,
    runtime: &LanRuntime,
) -> Result<LanServerInfo, String> {
    let _lifecycle = runtime.server_lifecycle.lock().await;
    if runtime.status.lock().map_err(|_| "LAN state unavailable")?.is_some() {
        return Err("LAN synchronization server is already running".to_string());
    }
    let (identity, cert_pem, key_pem, listener, port, lan_ips) =
        tauri::async_runtime::spawn_blocking({
            let app = app.clone();
            move || -> Result<_, String> {
                let identity = app
                    .state::<Database>()
                    .device_identity()
                    .map_err(|error| format!("Cannot read device identity: {error}"))?;
                let (cert_pem, key_pem) = ensure_material()?;
                // Retain the bound socket through server startup. Probing then dropping it
                // allows another process to take the port before the async server binds.
                let (listener, port) = bind_listener()?;
                let lan_ips = detected_lan_ipv4s();
                Ok((identity, cert_pem, key_pem, listener, port, lan_ips))
            }
        })
        .await
        .map_err(|error| format!("LAN server startup task failed: {error}"))??;

    let config = RustlsConfig::from_pem(cert_pem.as_bytes().to_vec(), key_pem.as_bytes().to_vec())
        .await
        .map_err(|error| format!("Cannot initialize LAN TLS: {error}"))?;
    let pairing = make_pairing_code()?;
    let addresses: Vec<String> = lan_ips.iter().map(|ip| ip.to_string()).collect();
    let mdns_ip = lan_ips.first().copied().map(std::net::IpAddr::V4);
    let status = LanStatus {
        port,
        addresses,
        fingerprint: fingerprint(&cert_pem),
        cert_pem,
        device_id: identity.id.clone(),
        device_name: identity.name.clone(),
    };
    let handle = Handle::new();
    let router = Router::new()
        .route("/info", get(info_handler))
        .route("/pair", post(pair_handler))
        .route("/sync", post(sync_handler))
        .layer(DefaultBodyLimit::max(MAX_SYNC_BYTES))
        .with_state(app.clone());
    let server_handle = handle.clone();
    let server = axum_server::from_tcp_rustls(listener, config)
        .map_err(|error| format!("Cannot initialize LAN server: {error}"))?;
    tauri::async_runtime::spawn(async move {
        let _ = server
            .handle(server_handle)
            .serve(router.into_make_service())
            .await;
    });

    let (mdns, service_fullname) = tauri::async_runtime::spawn_blocking({
        let id = identity.id.clone();
        let name = identity.name.clone();
        let fp = status.fingerprint.clone();
        move || {
            let mdns = mdns_sd::ServiceDaemon::new().ok();
            let mut service_fullname = None;
            if let (Some(daemon), Some(ip)) = (mdns.as_ref(), mdns_ip) {
                let host_label: String = name
                    .chars()
                    .map(|character| {
                        if character.is_ascii_alphanumeric() {
                            character
                        } else {
                            '-'
                        }
                    })
                    .collect();
                let host = format!("{host_label}.local.");
                let instance = format!("Course Planner {}", &id[..8.min(id.len())]);
                let properties = [
                    ("deviceId", id.as_str()),
                    ("deviceName", name.as_str()),
                    ("fingerprint", fp.as_str()),
                ];
                if let Ok(service) = mdns_sd::ServiceInfo::new(
                    SERVICE_TYPE,
                    &instance,
                    &host,
                    ip,
                    port,
                    &properties[..],
                ) {
                    if daemon.register(service.clone()).is_ok() {
                        service_fullname = Some(service.get_fullname().to_string());
                    }
                }
            }
            (mdns, service_fullname)
        }
    })
    .await
    .unwrap_or((None, None));
    *runtime.mdns.lock().map_err(|_| "LAN state unavailable")? = mdns;
    *runtime
        .service_fullname
        .lock()
        .map_err(|_| "LAN state unavailable")? = service_fullname;

    *runtime
        .status
        .lock()
        .map_err(|_| "LAN state unavailable")? = Some(status.clone());
    *runtime.handle.lock().map_err(|_| "LAN state unavailable")? = Some(handle);
    *runtime.pairing.lock().map_err(|_| "LAN state unavailable")? = Some(pairing.clone());
    Ok(LanServerInfo {
        device_id: identity.id,
        device_name: identity.name,
        port,
        addresses: status.addresses,
        fingerprint: status.fingerprint,
        pairing_code: pairing.code,
        expires_at: pairing.expires_at.to_rfc3339(),
    })
}

#[cfg(target_os = "windows")]
pub fn stop_server(runtime: &LanRuntime) {
    if let Ok(mut daemon) = runtime.mdns.lock() {
        if let Some(daemon) = daemon.take() {
            if let Ok(mut fullname) = runtime.service_fullname.lock() {
                if let Some(fullname) = fullname.take() {
                    let _ = daemon.unregister(&fullname);
                }
            }
            let _ = daemon.shutdown();
        }
    }
    if let Ok(mut handle) = runtime.handle.lock() {
        if let Some(handle) = handle.take() {
            handle.graceful_shutdown(Some(Duration::from_secs(1)));
        }
    }
    if let Ok(mut status) = runtime.status.lock() {
        *status = None;
    }
    if let Ok(mut pairing) = runtime.pairing.lock() {
        *pairing = None;
    }
}

#[cfg(target_os = "windows")]
fn build_server_info(status: &LanStatus, pairing: Option<&PairingCode>) -> LanServerInfo {
    LanServerInfo {
        device_id: status.device_id.clone(),
        device_name: status.device_name.clone(),
        port: status.port,
        addresses: status.addresses.clone(),
        fingerprint: status.fingerprint.clone(),
        pairing_code: pairing.map(|value| value.code.clone()).unwrap_or_default(),
        expires_at: pairing
            .map(|value| value.expires_at.to_rfc3339())
            .unwrap_or_default(),
    }
}

#[cfg(target_os = "windows")]
pub fn server_status(runtime: &LanRuntime) -> Result<Option<LanServerInfo>, String> {
    let Some(status) = runtime
        .status
        .lock()
        .map_err(|_| "LAN state unavailable")?
        .clone()
    else {
        return Ok(None);
    };
    let pairing = runtime
        .pairing
        .lock()
        .map_err(|_| "LAN state unavailable")?
        .clone();
    Ok(Some(build_server_info(&status, pairing.as_ref())))
}

/// Issue a fresh one-time code so another Android device can pair with the same
/// Windows authority. One code is consumed per successful pairing.
#[cfg(target_os = "windows")]
pub fn refresh_pairing_code(runtime: &LanRuntime) -> Result<LanServerInfo, String> {
    let status = runtime
        .status
        .lock()
        .map_err(|_| "LAN state unavailable")?
        .clone()
        .ok_or_else(|| "LAN synchronization server is not running".to_string())?;
    let pairing = make_pairing_code()?;
    *runtime
        .pairing
        .lock()
        .map_err(|_| "LAN state unavailable")? = Some(pairing.clone());
    Ok(build_server_info(&status, Some(&pairing)))
}

#[cfg(target_os = "android")]
pub fn discover(app: &AppHandle, timeout_ms: u64) -> Result<Vec<LanDiscovery>, String> {
    let _multicast_guard = crate::services::android_widget::acquire_multicast_lock();
    let timeout = Duration::from_millis(timeout_ms.clamp(500, 10_000));
    let daemon = mdns_sd::ServiceDaemon::new()
        .map_err(|error| format!("Cannot start mDNS discovery: {error}"))?;
    let receiver = daemon
        .browse(SERVICE_TYPE)
        .map_err(|error| format!("Cannot browse mDNS services: {error}"))?;
    let local_id = app
        .state::<Database>()
        .device_identity()
        .map(|identity| identity.id)
        .unwrap_or_default();
    let mut discovered: HashMap<String, LanDiscovery> = HashMap::new();
    let deadline = std::time::Instant::now() + timeout;
    while std::time::Instant::now() < deadline {
        match receiver.recv_timeout(Duration::from_millis(200)) {
            Ok(mdns_sd::ServiceEvent::ServiceResolved(info)) => {
                let Some(device_id) = info.get_property_val_str("deviceId") else {
                    continue;
                };
                if device_id == local_id || discovered.contains_key(device_id) {
                    continue;
                }
                let Some(address) = info
                    .get_addresses()
                    .iter()
                    .find(|address| address.is_ipv4())
                    .or_else(|| info.get_addresses().iter().next())
                else {
                    continue;
                };
                discovered.insert(
                    device_id.to_string(),
                    LanDiscovery {
                        device_id: device_id.to_string(),
                        device_name: info
                            .get_property_val_str("deviceName")
                            .unwrap_or("Course Planner device")
                            .to_string(),
                        address: address.to_string(),
                        port: info.get_port(),
                        fingerprint: info
                            .get_property_val_str("fingerprint")
                            .unwrap_or_default()
                            .to_string(),
                    },
                );
            }
            Ok(_) => {}
            Err(_) => {}
        }
    }
    let _ = daemon.shutdown();
    Ok(discovered.into_values().collect())
}

#[cfg(target_os = "android")]
pub async fn pair_remote(app: &AppHandle, input: PairLanInput) -> Result<LanPeer, String> {
    let address = input.address.trim();
    let base = lan_base_url(address, input.port)?;
    if input.code.len() != 6 {
        return Err("Pairing code must contain six digits".to_string());
    }
    let client = reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| "Cannot initialize LAN pairing client".to_string())?;
    let info: serde_json::Value = client
        .get(format!("{base}/info"))
        .send()
        .await
        .map_err(|_| "Cannot reach the LAN synchronization server".to_string())?
        .error_for_status()
        .map_err(|_| "LAN synchronization server rejected the request".to_string())?
        .json()
        .await
        .map_err(|_| "LAN server returned invalid information".to_string())?;
    let peer_id = info
        .get("deviceId")
        .and_then(|value| value.as_str())
        .ok_or_else(|| "LAN server did not identify itself".to_string())?
        .to_string();
    let peer_name = info
        .get("deviceName")
        .and_then(|value| value.as_str())
        .unwrap_or("Paired device")
        .to_string();
    let cert_pem = info
        .get("certPem")
        .and_then(|value| value.as_str())
        .ok_or_else(|| "LAN server did not provide a certificate".to_string())?
        .to_string();
    let fingerprint = fingerprint(&cert_pem);
    if input.fingerprint.trim().is_empty()
        || !fingerprint.eq_ignore_ascii_case(input.fingerprint.trim())
    {
        return Err("The pairing server certificate fingerprint does not match".to_string());
    }
    // The first request only obtains public information. Never send the code
    // or receive a token over that unauthenticated connection.
    let client = paired_client(&cert_pem, Duration::from_secs(20))?;
    let local = app.state::<Database>().device_identity()?;
    if peer_id == local.id {
        return Err("Cannot pair a device with itself".to_string());
    }

    let response: serde_json::Value = client
        .post(format!("{base}/pair"))
        .json(&serde_json::json!({
            "code": input.code.trim(),
            "deviceId": local.id,
            "deviceName": local.name,
        }))
        .send()
        .await
        .map_err(|_| "Cannot complete LAN pairing".to_string())?
        .error_for_status()
        .map_err(|_| "Pairing code was rejected or expired".to_string())?
        .json()
        .await
        .map_err(|_| "LAN server returned an invalid pairing response".to_string())?;
    let token = response
        .get("token")
        .and_then(|value| value.as_str())
        .ok_or_else(|| "LAN server did not issue a sync token".to_string())?;
    secure_store::set_named_secret(&format!("peer-token-{peer_id}"), token)?;
    app.state::<Database>().upsert_lan_peer(
        &peer_id,
        &peer_name,
        &fingerprint,
        None,
        Some(address),
        Some(input.port as i64),
        Some(&cert_pem),
    )
}

#[cfg(target_os = "android")]
pub async fn sync_peer(app: &AppHandle, peer_id: &str) -> Result<LanSyncResult, String> {
    sync_peer_impl(app, peer_id, false).await
}

#[cfg(target_os = "android")]
async fn sync_peer_impl(app: &AppHandle, peer_id: &str, require_auto: bool) -> Result<LanSyncResult, String> {
    let runtime = app.state::<LanRuntime>();
    let _guard = runtime.outbound.lock().await;
    let db = app.state::<Database>();
    if require_auto && db.get_setting("android_lan_auto_sync")?.as_deref() != Some("true") {
        return Err("Automatic synchronization is disabled".into());
    }
    #[cfg(target_os = "android")]
    if require_auto && !crate::services::android_widget::local_network_available()? {
        return Err("Local network is unavailable".into());
    }
    let peer = db
        .lan_peer_record(peer_id)?
        .ok_or_else(|| "Paired device not found".to_string())?;
    // Clients store the last Windows-authority revision they applied. A missing
    // value means this is the first sync and requires a full snapshot.
    let authority_revision = peer
        .sync_cursor
        .as_deref()
        .and_then(|value| value.parse::<i64>().ok());
    let local_sent_cursor = peer
        .sent_cursor
        .as_deref()
        .and_then(|value| value.parse::<i64>().ok());
    let address = peer.address.ok_or_else(|| "Paired device has no address".to_string())?;
    #[cfg(target_os = "android")]
    if require_auto && !is_auto_address(&address) {
        return Err("Automatic synchronization requires a private IP address".into());
    }
    let port = peer.port.ok_or_else(|| "Paired device has no port".to_string())?;
    let cert_pem = peer.cert_pem.ok_or_else(|| "Paired device certificate is missing".to_string())?;
    let token = secure_store::get_named_secret(&format!("peer-token-{peer_id}"))?
        .ok_or_else(|| "Paired device token is missing; pair again".to_string())?;
    let client = paired_client(&cert_pem, Duration::from_secs(45))?;
    // Upload only local changes recorded by this client's own triggers. The
    // first sync sends the complete local schedule. Applied authority data also
    // advances the local log; the sent cursor is moved past it after a
    // successful apply so it is not echoed back unnecessarily.
    let local_current = db.sync_revision()?;
    let local_since = local_sent_cursor.filter(|value| *value >= 0 && *value <= local_current);
    let (_, bundle) = db.export_authoritative_bundle(local_since)?;
    let port = u16::try_from(port).ok().filter(|port| *port != 0).ok_or("Invalid LAN port")?;
    let payload = bounded_json(&SyncRequest {
        since_revision: authority_revision,
        bundle,
    })?;

    let send_once = |target_address: &str, target_port: u16| {
        let client = client.clone();
        let token = token.clone();
        let payload = payload.clone();
        let target_address = target_address.to_string();
        async move {
            let base = lan_base_url(&target_address, target_port)?;
            client
                .post(format!("{base}/sync"))
                .bearer_auth(token)
                .header("x-courseplanner-nonce", Uuid::new_v4().to_string())
                .header("x-courseplanner-timestamp", Utc::now().to_rfc3339())
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(payload)
                .send()
                .await
                .map_err(|_| "Cannot reach the paired LAN device".to_string())
        }
    };

    let mut response = match send_once(&address, port).await {
        Ok(resp) => resp,
        Err(initial_err) => {
            // If Windows changed its DHCP IP or port on the LAN, attempt mDNS rediscovery
            // strictly matched by both paired device ID and verified certificate fingerprint.
            let peer_id_owned = peer.id.clone();
            let peer_fp = peer.fingerprint.clone();
            let app_clone = app.clone();
            let rediscovered = tauri::async_runtime::spawn_blocking(move || {
                discover(&app_clone, 1800)
                    .ok()
                    .and_then(|list| {
                        list.into_iter().find(|entry| {
                            entry.device_id == peer_id_owned
                                && !peer_fp.is_empty()
                                && entry.fingerprint.eq_ignore_ascii_case(&peer_fp)
                        })
                    })
            })
            .await
            .ok()
            .flatten();

            if let Some(found) = rediscovered {
                let endpoint_changed = found.address != address || found.port != port;
                let auto_ok = !require_auto || is_auto_address(&found.address);
                if endpoint_changed && auto_ok && found.port != 0 {
                    let retry = send_once(&found.address, found.port).await?;
                    let _ = db.update_lan_peer_endpoint(&peer.id, &found.address, i64::from(found.port));
                    let _ = app.emit("lan-peers-changed", ());
                    retry
                } else {
                    return Err(initial_err);
                }
            } else {
                return Err(initial_err);
            }
        }
    };
    if response.status() == reqwest::StatusCode::PAYLOAD_TOO_LARGE {
        return Err(SYNC_TOO_LARGE.into());
    }
    if !response.status().is_success() { return Err("Paired LAN device rejected synchronization".into()); }
    if response.content_length().is_some_and(|size| size > MAX_SYNC_BYTES as u64) {
        return Err(SYNC_TOO_LARGE.into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| "Cannot read paired LAN device response")? {
        if chunk.len() > MAX_SYNC_BYTES.saturating_sub(bytes.len()) { return Err(SYNC_TOO_LARGE.into()); }
        bytes.extend_from_slice(&chunk);
    }
    let response: SyncResponse = serde_json::from_slice(&bytes)
        .map_err(|_| "Windows authority returned invalid sync data".to_string())?;
    if response.revision < 0 {
        return Err("Windows authority returned an invalid revision".to_string());
    }
    let local_before_apply = db.sync_revision()?;
    let summary = db.apply_authoritative_bundle(response.bundle, response.full)?;
    let local_after = db.sync_revision()?;
    let next_sent_cursor = if local_before_apply == local_current {
        local_after
    } else {
        // Local edits happened while the HTTP request was in flight; keep sent_cursor
        // at `local_current` so those concurrent local edits upload on the next sync.
        local_current
    };
    let _ = crate::services::android_widget::notify_schedule_change();
    let _ = app.emit("schedule-synced", ());
    let _ = app.emit("workspace-data-updated", ());
    if !summary.conflicts.is_empty() { let _ = app.emit("lan-sync-conflicts", ()); }
    let synced_at = Utc::now().to_rfc3339();
    db.touch_lan_peer(peer_id, &synced_at)?;
    db.set_lan_peer_cursor(peer_id, &response.revision.to_string())?;
    db.set_lan_peer_sent_cursor(peer_id, &next_sent_cursor.to_string())?;
    Ok(LanSyncResult {
        peer_id: peer_id.to_string(),
        synced_at,
        summary,
        remote_summary: response.summary,
    })
}

#[cfg(target_os = "android")]
pub fn spawn_android_auto_sync(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut next = std::time::Instant::now();
        let mut was_ready = false;
        loop {
            tokio::time::sleep(Duration::from_secs(15)).await;
            let db = app.state::<Database>();
            let enabled = db.get_setting("android_lan_auto_sync").ok().flatten().as_deref() == Some("true");
            let ready = enabled && crate::services::android_widget::local_network_available().unwrap_or(false);
            let due = auto_sync_due(enabled, ready, was_ready, std::time::Instant::now() >= next);
            if !ready { was_ready = false; continue; }
            was_ready = true;
            if !due { continue; }
            let peers = match db.list_lan_peers() { Ok(value) => value, Err(_) => { next = std::time::Instant::now() + Duration::from_secs(120); continue; } };
            let mut attempted = 0;
            let mut failures = 0;
            let mut conflicts = false;
            for peer in peers.into_iter().filter(|p| p.address.as_deref().is_some_and(is_auto_address) && p.port.is_some()) {
                if db.get_setting("android_lan_auto_sync").ok().flatten().as_deref() != Some("true") { break; }
                attempted += 1;
                match sync_peer_impl(&app, &peer.id, true).await {
                    Ok(result) => { conflicts |= !result.summary.conflicts.is_empty() || !result.remote_summary.conflicts.is_empty(); }
                    Err(_) => failures += 1,
                }
            }
            if attempted > 0 {
                let state = if failures > 0 { "partial" } else if conflicts { "conflicts" } else { "success" };
                let _ = db.set_setting("android_lan_auto_last", &format!("{}|{}", Utc::now().to_rfc3339(), state));
                let _ = app.emit("lan-auto-sync-status", ());
            }
            next = std::time::Instant::now() + Duration::from_secs(if failures > 0 { 120 } else { 900 });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_replay_window_and_single_use_nonce_are_enforced() {
        let now = DateTime::parse_from_rfc3339("2026-11-30T10:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert!(timestamp_is_fresh("2026-11-30T10:04:59Z", now));
        assert!(timestamp_is_fresh("2026-11-30T09:55:01Z", now));
        assert!(!timestamp_is_fresh("2026-11-30T09:50:00Z", now));
        assert!(!timestamp_is_fresh("not-a-date", now));

        let mut seen = HashMap::new();
        let nonce = "0123456789abcdef";
        assert!(accept_nonce(&mut seen, nonce, now));
        assert!(!accept_nonce(&mut seen, nonce, now));
        assert!(!accept_nonce(&mut seen, "short", now));
        assert!(!accept_nonce(&mut seen, "has spaces in the nonce", now));
        assert!(accept_nonce(
            &mut seen,
            "abcdef0123456789",
            now + chrono::Duration::seconds(NONCE_TTL_SECONDS + 1)
        ));
        assert_eq!(seen.len(), 1, "expired replay entries must be pruned");
    }

    #[test]
    fn sync_payload_limit_counts_encoded_bytes() {
        let fits = "a".repeat(MAX_SYNC_BYTES - 2);
        assert_eq!(bounded_json(&fits).unwrap().len(), MAX_SYNC_BYTES);
        assert_eq!(bounded_json(&(fits + "a")).unwrap_err(), SYNC_TOO_LARGE);
        assert_eq!(bounded_json(&"测".repeat(MAX_SYNC_BYTES / 3)).unwrap_err(), SYNC_TOO_LARGE);
    }

    #[test]
    fn automatic_sync_only_uses_literal_private_addresses() {
        assert!(is_auto_address("192.168.1.2"));
        assert!(is_auto_address("10.0.0.3"));
        assert!(is_auto_address("[fd00::42]"));
        assert!(!is_auto_address("example.com"));
        assert!(!is_auto_address("8.8.8.8"));
        assert!(!is_auto_address("127.0.0.1"));
        assert!(!is_auto_address("[[fd00::42]]"));
    }

    #[test]
    fn lan_addresses_are_single_hosts_and_ipv6_is_bracketed() {
        assert_eq!(lan_base_url("fd00::42", 47654).unwrap(), "https://[fd00::42]:47654");
        assert_eq!(lan_base_url("[fd00::42]", 47654).unwrap(), "https://[fd00::42]:47654");
        assert_eq!(lan_base_url("192.168.1.2", 443).unwrap(), "https://192.168.1.2:443");
        assert!(lan_base_url("host@other.example", 443).is_err());
        assert!(lan_base_url("host/path", 443).is_err());
        assert!(lan_base_url("host:1234", 443).is_err());
        assert!(lan_base_url("host", 0).is_err());
    }

    #[test]
    fn automatic_sync_needs_opt_in_and_local_network() {
        assert!(!auto_sync_due(false, true, false, true));
        assert!(!auto_sync_due(true, false, false, true));
        assert!(auto_sync_due(true, true, false, false));
        assert!(!auto_sync_due(true, true, true, false));
        assert!(auto_sync_due(true, true, true, true));
    }

    #[test]
    fn lan_address_selection_excludes_loopback_vpn_tun_and_virtual_adapters() {
        use std::net::{IpAddr, Ipv4Addr};
        let interfaces = vec![
            ("Loopback Pseudo-Interface 1".to_string(), IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1))),
            ("Clash".to_string(), IpAddr::V4(Ipv4Addr::new(198, 18, 0, 1))),
            (
                "vEthernet (WSL (Hyper-V firewall))".to_string(),
                IpAddr::V4(Ipv4Addr::new(192, 168, 80, 1)),
            ),
            ("WLAN".to_string(), IpAddr::V4(Ipv4Addr::new(192, 168, 50, 149))),
        ];
        // Even when Clash TUN is the system default route (198.18.0.1), only the real WLAN IP is chosen.
        let picked = select_lan_ipv4_addresses(
            &interfaces,
            Some(IpAddr::V4(Ipv4Addr::new(198, 18, 0, 1))),
        );
        assert_eq!(picked, vec![Ipv4Addr::new(192, 168, 50, 149)]);

        // Real detection on this machine must never return loopback or 198.18.x.x.
        for ip in detected_lan_ipv4s() {
            assert!(!ip.is_loopback());
            assert!(ip.is_private());
        }
    }

    #[test]
    fn listener_reserves_the_reported_port() {
        let (listener, port) = bind_listener().unwrap();
        assert_eq!(listener.local_addr().unwrap().port(), port);
        assert!(std::net::TcpListener::bind(("0.0.0.0", port)).is_err());
    }

    #[test]
    fn paired_client_only_accepts_verified_certificate() {
        tauri::async_runtime::block_on(async {
            let identity = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
            let other = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
            let cert = identity.cert.pem();
            let config = RustlsConfig::from_pem(
                cert.clone().into_bytes(),
                identity.signing_key.serialize_pem().into_bytes(),
            ).await.unwrap();
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let handle = Handle::new();
            let server_handle = handle.clone();
            let server = tauri::async_runtime::spawn(async move {
                axum_server::from_tcp_rustls(listener, config).unwrap()
                    .handle(server_handle)
                    .serve(Router::new().route("/", get(|| async { "ok" })).into_make_service())
                    .await.unwrap();
            });
            let url = format!("https://{address}/");
            assert!(paired_client(&cert, Duration::from_secs(5)).unwrap().get(&url).send().await.is_ok());
            assert!(paired_client(&other.cert.pem(), Duration::from_secs(5)).unwrap().get(&url).send().await.is_err());
            handle.shutdown();
            server.await.unwrap();
        });
    }
}
