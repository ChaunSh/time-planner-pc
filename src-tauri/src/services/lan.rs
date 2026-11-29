use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Mutex;
use std::time::Duration;

use axum::extract::{DefaultBodyLimit, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use axum_server::tls_rustls::RustlsConfig;
use axum_server::Handle;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use crate::database::Database;
use crate::models::{
    LanDiscovery, LanPeer, LanServerInfo, LanSyncResult, PairLanInput, SyncBundle,
    SyncMergeSummary,
};
use crate::services::secure_store;

const DEFAULT_PORT_START: u16 = 47654;
const PORT_ATTEMPTS: u16 = 16;
const MATERIAL_SECRET: &str = "device-identity-material";
const CODE_TTL_MINUTES: i64 = 5;
const SERVICE_TYPE: &str = "_courseplanner._tcp.local.";

#[derive(Default)]
pub struct LanRuntime {
    pairing: Mutex<Option<PairingCode>>,
    status: Mutex<Option<LanStatus>>,
    handle: Mutex<Option<Handle<SocketAddr>>>,
    mdns: Mutex<Option<mdns_sd::ServiceDaemon>>,
    service_fullname: Mutex<Option<String>>,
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

#[derive(Deserialize)]
struct SyncQuery {
    since: Option<String>,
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
struct SyncEnvelope {
    bundle: SyncBundle,
    summary: SyncMergeSummary,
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

fn local_addresses() -> Vec<String> {
    let mut addresses = vec!["127.0.0.1".to_string()];
    if let Ok(ip) = local_ip_address::local_ip() {
        let value = ip.to_string();
        if !addresses.contains(&value) {
            addresses.push(value);
        }
    }
    addresses
}

#[cfg(target_os = "windows")]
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

#[cfg(not(target_os = "windows"))]
fn ensure_material() -> Result<(String, String), String> {
    Err("LAN device identity storage is currently available on Windows only".to_string())
}

fn fingerprint(cert_pem: &str) -> String {
    hex::encode(Sha256::digest(cert_pem.as_bytes()))
}

fn choose_port() -> Result<u16, String> {
    for offset in 0..PORT_ATTEMPTS {
        let port = DEFAULT_PORT_START + offset;
        if std::net::TcpListener::bind(("0.0.0.0", port)).is_ok() {
            return Ok(port);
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

    let status = runtime
        .status
        .lock()
        .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "LAN state unavailable"))?
        .clone()
        .ok_or_else(|| api_error(StatusCode::SERVICE_UNAVAILABLE, "LAN server is not running"))?;
    let token = Uuid::new_v4().to_string();
    let token_hash = hash_token(&token);
    let db = app.state::<Database>();
    db.upsert_lan_peer(
        request.device_id.trim(),
        request.device_name.trim(),
        "",
        Some(&token_hash),
        None,
        None,
        None,
    )
    .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "Cannot store paired device"))?;

    Ok(Json(PairResponse {
        token,
        peer_id: request.device_id.trim().to_string(),
        device_id: status.device_id,
        device_name: status.device_name,
        fingerprint: status.fingerprint,
        cert_pem: status.cert_pem,
    }))
}

async fn sync_handler(
    State(app): State<AppHandle>,
    Query(query): Query<SyncQuery>,
    headers: HeaderMap,
    Json(bundle): Json<SyncBundle>,
) -> Result<Json<SyncEnvelope>, ApiError> {
    let authorization = headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, "Missing sync token"))?;
    let db = app.state::<Database>();
    let peer = db
        .peer_by_token_hash(&hash_token(authorization))
        .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "Cannot verify sync token"))?
        .ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, "Invalid sync token"))?;

    let summary = db
        .merge_sync_bundle(bundle)
        .map_err(|_| api_error(StatusCode::BAD_REQUEST, "Sync bundle could not be merged"))?;
    let response = db
        .export_sync_bundle_since(query.since.as_deref())
        .map_err(|error| api_error(StatusCode::BAD_REQUEST, &error))?;
    db.touch_lan_peer(&peer.id, &Utc::now().to_rfc3339())
        .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "Cannot record sync"))?;
    Ok(Json(SyncEnvelope {
        bundle: response,
        summary,
    }))
}

pub async fn start_server(
    app: AppHandle,
    runtime: &LanRuntime,
) -> Result<LanServerInfo, String> {
    if runtime.status.lock().map_err(|_| "LAN state unavailable")?.is_some() {
        return Err("LAN synchronization server is already running".to_string());
    }
    let identity = app
        .state::<Database>()
        .device_identity()
        .map_err(|error| format!("Cannot read device identity: {error}"))?;
    let (cert_pem, key_pem) = ensure_material()?;
    let config = RustlsConfig::from_pem(cert_pem.as_bytes().to_vec(), key_pem.as_bytes().to_vec())
        .await
        .map_err(|error| format!("Cannot initialize LAN TLS: {error}"))?;
    let port = choose_port()?;
    let pairing = make_pairing_code()?;
    let status = LanStatus {
        port,
        addresses: local_addresses(),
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
        .layer(DefaultBodyLimit::max(16 * 1024 * 1024))
        .with_state(app.clone());
    let server_handle = handle.clone();
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    tauri::async_runtime::spawn(async move {
        let _ = axum_server::bind_rustls(addr, config)
            .handle(server_handle)
            .serve(router.into_make_service())
            .await;
    });

    let mdns = mdns_sd::ServiceDaemon::new().ok();
    let mut service_fullname = None;
    if let (Some(daemon), Ok(ip)) = (mdns.as_ref(), local_ip_address::local_ip()) {
        let host_label: String = identity
            .name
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
        let instance = format!("Course Planner {}", &identity.id[..8.min(identity.id.len())]);
        let properties = [
            ("deviceId", identity.id.as_str()),
            ("deviceName", identity.name.as_str()),
            ("fingerprint", status.fingerprint.as_str()),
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
    Ok(Some(LanServerInfo {
        device_id: status.device_id,
        device_name: status.device_name,
        port: status.port,
        addresses: status.addresses,
        fingerprint: status.fingerprint,
        pairing_code: pairing.as_ref().map(|value| value.code.clone()).unwrap_or_default(),
        expires_at: pairing
            .map(|value| value.expires_at.to_rfc3339())
            .unwrap_or_default(),
    }))
}

pub fn discover(app: &AppHandle, timeout_ms: u64) -> Result<Vec<LanDiscovery>, String> {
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

pub async fn pair_remote(app: &AppHandle, input: PairLanInput) -> Result<LanPeer, String> {
    let address = input.address.trim();
    if address.is_empty() || address.len() > 255 || input.port == 0 {
        return Err("A LAN address and port are required".to_string());
    }
    if input.code.len() != 6 {
        return Err("Pairing code must contain six digits".to_string());
    }
    let base = format!("https://{address}:{}", input.port);
    let client = reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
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

pub async fn sync_peer(app: &AppHandle, peer_id: &str) -> Result<LanSyncResult, String> {
    let db = app.state::<Database>();
    let peer = db
        .lan_peer_record(peer_id)?
        .ok_or_else(|| "Paired device not found".to_string())?;
    let address = peer.address.ok_or_else(|| "Paired device has no address".to_string())?;
    let port = peer.port.ok_or_else(|| "Paired device has no port".to_string())?;
    let cert_pem = peer.cert_pem.ok_or_else(|| "Paired device certificate is missing".to_string())?;
    let token = secure_store::get_named_secret(&format!("peer-token-{peer_id}"))?
        .ok_or_else(|| "Paired device token is missing; pair again".to_string())?;
    let certificate = reqwest::Certificate::from_pem(cert_pem.as_bytes())
        .map_err(|_| "Paired device certificate is invalid".to_string())?;
    let client = reqwest::Client::builder()
        .add_root_certificate(certificate)
        .danger_accept_invalid_hostnames(true)
        .timeout(Duration::from_secs(45))
        .build()
        .map_err(|_| "Cannot initialize LAN sync client".to_string())?;
    let since = peer
        .sync_cursor
        .as_deref()
        .and_then(|cursor| DateTime::parse_from_rfc3339(cursor).ok())
        .map(|cursor| {
            (cursor.with_timezone(&Utc) - chrono::Duration::minutes(5)).to_rfc3339()
        });
    let bundle = db.export_sync_bundle_since(since.as_deref())?;
    let mut request = client
        .post(format!("https://{address}:{port}/sync"))
        .bearer_auth(token);
    if let Some(since) = &since {
        request = request.query(&[("since", since)]);
    }
    let response: SyncEnvelope = request
        .json(&bundle)
        .send()
        .await
        .map_err(|_| "Cannot reach the paired LAN device".to_string())?
        .error_for_status()
        .map_err(|_| "Paired LAN device rejected synchronization".to_string())?
        .json()
        .await
        .map_err(|_| "Paired LAN device returned invalid sync data".to_string())?;
    let next_cursor = response.bundle.generated_at.clone();
    let summary = db.merge_sync_bundle(response.bundle)?;
    let synced_at = Utc::now().to_rfc3339();
    db.touch_lan_peer(peer_id, &synced_at)?;
    db.set_lan_peer_cursor(peer_id, &next_cursor)?;
    Ok(LanSyncResult {
        peer_id: peer_id.to_string(),
        synced_at,
        summary,
    })
}
