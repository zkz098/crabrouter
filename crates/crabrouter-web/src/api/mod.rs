mod auth;
mod diag;

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use axum::Json;
use axum::extract::{ConnectInfo, Extension, Path as AxumPath, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};

pub use auth::{
    ApiError, ErrorBody, WsTicketStore, require_auth_if_initialized, strict_auth_middleware,
    validate_ws_origin,
};
use auth::{extract_token, require_internal_hook_or_auth, session_cookie_header};
use crabrouter_core::{CommitStatus, ConfigSnapshotSummary, CoreError};
use crabrouter_model::{
    ConntrackEntry, ConntrackKillRequest, DhcpLeaseEntry, EbpfRuntimeStatus,
    HardwareHealthSnapshot, HostInterfaceSnapshot, LanConfig, MultiWanRuntimeStatus, RouterConfig,
    UpnpLeaseEntry, WanConfig, WanRuntimeState, WolRequest, WolResult,
};
use crabrouter_net::{
    WanLeaseEvent, collect_hardware_health, kill_conntrack_flow, read_conntrack_table,
    read_host_interfaces, render_dhcpcd_conf, render_nftables_ruleset, render_nic_tuning_script,
    render_pppd_peer, render_systemd_link_files, render_tc_qos_script, render_udev_net_rules,
    send_wol_packet,
};
use crabrouter_services::{
    SystemdUnitStatus, generate_wireguard_keypair as svc_gen_wg_keypair, read_online_clients,
    read_upnp_leases, render_avahi_daemon_conf, render_chrony_conf, render_containers_conf,
    render_crabdns_toml, render_crowdsec_bouncer_conf, render_dnsmasq_conf, render_igmpproxy_conf,
    render_miniupnpd_conf, render_ndppd_conf, render_registries_conf, render_udpxy_env,
    render_wg_quick_conf,
};
pub use diag::{
    DiagCommandResult, Iperf3Request, PingRequest, TracerouteRequest, diag_iperf3,
    diag_logs_snapshot, diag_logs_ws, diag_ping, diag_traceroute,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::AppState;

#[derive(Serialize, TS)]
#[ts(export)]
pub struct HealthResponse {
    pub status: String,
    pub version: String,
}

#[derive(Serialize, TS)]
#[ts(export)]
pub struct RenderedFilePreview {
    pub name: String,
    pub content: String,
}

#[derive(Serialize, TS)]
#[ts(export)]
pub struct RenderedConfigsPreview {
    pub nftables: String,
    pub tc_qos: String,
    pub dnsmasq: String,
    pub crabdns: String,
    pub chrony: String,
    pub dhcpcd: String,
    pub udev_rules: String,
    pub wg_quick: String,
    pub miniupnpd: String,
    pub ndppd: String,
    pub avahi_daemon: String,
    pub igmpproxy: String,
    pub udpxy_env: String,
    pub crowdsec_bouncer: String,
    pub nic_tuning: String,
    pub containers_conf: String,
    pub registries_conf: String,
    pub systemd_links: Vec<RenderedFilePreview>,
    pub pppd_peers: Vec<RenderedFilePreview>,
}

#[derive(Serialize, TS)]
#[ts(export)]
pub struct SetupStatusResponse {
    pub initialized: bool,
    pub authenticated: bool,
}

#[derive(Deserialize, TS)]
#[ts(export)]
pub struct SetupInitRequest {
    pub admin_username: String,
    pub admin_password: String,
    pub hostname: String,
    pub timezone: String,
    pub wan: WanConfig,
    pub lan: LanConfig,
}

#[derive(Deserialize, TS)]
#[ts(export)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Serialize, TS)]
#[ts(export)]
pub struct AuthTokenResponse {
    pub token: String,
    pub username: String,
}

#[derive(Serialize, TS)]
#[ts(export)]
pub struct WireGuardKeypairResponse {
    pub private_key: String,
    pub public_key: String,
}

pub async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    })
}

pub async fn setup_status_with_headers(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SetupStatusResponse>, ApiError> {
    let initialized = state.engine.db().is_initialized()?;
    let authenticated = if initialized {
        match extract_token(&headers) {
            Some(tok) => state.engine.db().verify_session_token(&tok)?,
            None => false,
        }
    } else {
        true
    };
    Ok(Json(SetupStatusResponse {
        initialized,
        authenticated,
    }))
}

pub async fn setup_init(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<SetupInitRequest>,
) -> Result<Response, ApiError> {
    if state.engine.db().is_initialized()? {
        return Err(ApiError(CoreError::Transaction(
            "router is already initialized".to_string(),
        )));
    }
    let mut cfg = (*state.engine.active_config()).clone();
    cfg.system.hostname = req.hostname;
    cfg.system.timezone = req.timezone;
    cfg.wans = vec![req.wan];
    cfg.lans = vec![req.lan];
    cfg.validate()?;

    let engine_for_creds = Arc::clone(&state.engine);
    let admin_user = req.admin_username.clone();
    let admin_pass = req.admin_password.clone();
    tokio::task::spawn_blocking(move || {
        engine_for_creds
            .db()
            .set_admin_credentials(&admin_user, &admin_pass)
    })
    .await
    .map_err(|e| CoreError::Auth(e.to_string()))??;

    state.engine.begin_commit(cfg).await?;
    state.engine.confirm_commit().await?;

    let token = state.engine.db().issue_session_token(&req.admin_username)?;
    let body = AuthTokenResponse {
        token: token.clone(),
        username: req.admin_username,
    };
    let mut resp = Json(body).into_response();
    if let Ok(cookie_val) = session_cookie_header(&token, &headers).parse() {
        resp.headers_mut().insert(header::SET_COOKIE, cookie_val);
    }
    Ok(resp)
}

pub async fn auth_login(
    State(state): State<AppState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    headers: HeaderMap,
    Json(req): Json<LoginRequest>,
) -> Result<Response, ApiError> {
    let rate_key = crate::rate_limit::make_login_key(peer.map(|Extension(c)| c.0), &req.username);
    if let Err(retry_after) = crate::rate_limit::check_login_allowed(&rate_key) {
        return Ok((
            StatusCode::TOO_MANY_REQUESTS,
            Json(ErrorBody {
                error: format!("too many failed login attempts; retry in {retry_after}s"),
            }),
        )
            .into_response());
    }
    let engine_for_auth = Arc::clone(&state.engine);
    let user = req.username.clone();
    let pass = req.password.clone();
    let auth_res = tokio::task::spawn_blocking(move || {
        engine_for_auth
            .db()
            .verify_login_and_issue_token(&user, &pass)
    })
    .await
    .map_err(|e| CoreError::Auth(e.to_string()))?;

    let token = match auth_res {
        Ok(tok) => {
            crate::rate_limit::clear_login_failures(&rate_key);
            tok
        }
        Err(err) => {
            crate::rate_limit::record_login_failure(&rate_key);
            return Err(err.into());
        }
    };
    let body = AuthTokenResponse {
        token: token.clone(),
        username: req.username,
    };
    let mut resp = Json(body).into_response();
    if let Ok(cookie_val) = session_cookie_header(&token, &headers).parse() {
        resp.headers_mut().insert(header::SET_COOKIE, cookie_val);
    }
    Ok(resp)
}

pub async fn auth_logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    if let Some(tok) = extract_token(&headers) {
        let _ = state.engine.db().revoke_session_token(&tok);
    }
    let mut resp = StatusCode::NO_CONTENT.into_response();
    if let Ok(cookie_val) =
        "crabrouter_session=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0".parse()
    {
        resp.headers_mut().insert(header::SET_COOKIE, cookie_val);
    }
    Ok(resp)
}

pub async fn status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<CommitStatus>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    Ok(Json(state.engine.status().await))
}

pub async fn interfaces(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<HostInterfaceSnapshot>>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let list = tokio::task::spawn_blocking(read_host_interfaces)
        .await
        .map_err(|e| CoreError::Transaction(e.to_string()))??;
    Ok(Json(list))
}

pub async fn wan_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<WanRuntimeState>>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let mut live = state.wan_bus.snapshot().await;
    if live.is_empty() {
        live = state.engine.db().list_wan_states()?;
    }
    Ok(Json(live))
}

pub async fn multi_wan_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<MultiWanRuntimeStatus>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    Ok(Json(state.multi_wan.snapshot().await))
}

pub async fn multi_wan_probe_now(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<MultiWanRuntimeStatus>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    Ok(Json(state.multi_wan.run_probe_cycle().await))
}

#[derive(Deserialize, TS)]
#[ts(export)]
pub struct EbpfDnsEventRequest {
    pub domain: String,
    pub ips: Vec<String>,
    #[serde(default = "default_dns_ttl")]
    #[ts(type = "number")]
    pub ttl_secs: u64,
}

const fn default_dns_ttl() -> u64 {
    300
}

#[derive(Serialize, TS)]
#[ts(export)]
pub struct EbpfDnsIngestResponse {
    pub inserted: u32,
}

pub async fn ebpf_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<EbpfRuntimeStatus>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let cfg = state.engine.active_config();
    Ok(Json(state.ebpf.snapshot(&cfg).await))
}

pub async fn ingest_ebpf_dns_event(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<EbpfDnsEventRequest>,
) -> Result<Json<EbpfDnsIngestResponse>, ApiError> {
    require_internal_hook_or_auth(&state, &headers)?;
    let cfg = state.engine.active_config();
    let inserted = state
        .ebpf
        .ingest_dns_resolution(&cfg, &req.domain, &req.ips, req.ttl_secs)
        .await?;
    Ok(Json(EbpfDnsIngestResponse { inserted }))
}

pub async fn ingest_wan_event(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(event): Json<WanLeaseEvent>,
) -> Result<StatusCode, ApiError> {
    require_internal_hook_or_auth(&state, &headers)?;
    state.wan_bus.emit(event).await;
    Ok(StatusCode::ACCEPTED)
}

pub async fn get_config(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<RouterConfig>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let mut cfg = (*state.engine.active_config()).clone();
    if !state.engine.db().is_initialized()? {
        for wan in &mut cfg.wans {
            wan.pppoe_password = None;
        }
        cfg.wireguard.private_key = None;
        cfg.ddns.token = None;
        cfg.crowdsec.enroll_key = None;
    }
    Ok(Json(cfg))
}

pub async fn preview_rendered(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<RenderedConfigsPreview>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let cfg = state.engine.active_config();
    let systemd_links = render_systemd_link_files(&cfg.interface_pins)
        .into_iter()
        .map(|(name, content)| RenderedFilePreview { name, content })
        .collect();
    let pppd_peers = cfg
        .wans
        .iter()
        .filter(|w| w.proto == crabrouter_model::WanProto::Pppoe)
        .map(|w| RenderedFilePreview {
            name: format!("crabrouter-{}", w.name),
            content: render_pppd_peer(w),
        })
        .collect();

    let wg_quick = render_wg_quick_conf(
        &cfg,
        cfg.wireguard
            .private_key
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("<SERVER_PRIVATE_KEY>"),
    )?;

    Ok(Json(RenderedConfigsPreview {
        nftables: render_nftables_ruleset(&cfg),
        tc_qos: render_tc_qos_script(&cfg),
        dnsmasq: render_dnsmasq_conf(&cfg)?,
        crabdns: render_crabdns_toml(&cfg)?,
        chrony: render_chrony_conf(&cfg),
        dhcpcd: render_dhcpcd_conf(&cfg),
        udev_rules: render_udev_net_rules(&cfg.interface_pins),
        wg_quick,
        miniupnpd: render_miniupnpd_conf(&cfg),
        ndppd: render_ndppd_conf(&cfg),
        avahi_daemon: render_avahi_daemon_conf(&cfg),
        igmpproxy: render_igmpproxy_conf(&cfg),
        udpxy_env: render_udpxy_env(&cfg),
        crowdsec_bouncer: render_crowdsec_bouncer_conf(&cfg),
        nic_tuning: render_nic_tuning_script(&cfg),
        containers_conf: render_containers_conf(&cfg),
        registries_conf: render_registries_conf(&cfg),
        systemd_links,
        pppd_peers,
    }))
}

pub async fn upnp_leases(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<UpnpLeaseEntry>>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    if state.dry_run {
        return Ok(Json(Vec::new()));
    }
    Ok(Json(read_upnp_leases(Path::new(
        "/run/crabrouter/upnp.leases",
    ))))
}

pub async fn begin_commit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(next): Json<RouterConfig>,
) -> Result<Json<CommitStatus>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let status = state.engine.begin_commit(next).await?;
    let cfg = state.engine.active_config();
    if let Err(err) = state.ebpf.sync_config(&cfg).await {
        tracing::warn!(error = %err, "eBPF sync after commit failed");
    }
    Ok(Json(status))
}

pub async fn confirm_commit(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<CommitStatus>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let status = state.engine.confirm_commit().await?;
    Ok(Json(status))
}

pub async fn rollback_commit(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<CommitStatus>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let status = state.engine.rollback_pending().await?;
    let cfg = state.engine.active_config();
    if let Err(err) = state.ebpf.sync_config(&cfg).await {
        tracing::warn!(error = %err, "eBPF sync after rollback failed");
    }
    Ok(Json(status))
}

pub async fn config_history(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<ConfigSnapshotSummary>>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    Ok(Json(state.engine.list_history()?))
}

pub async fn restore_history(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(generation): AxumPath<u64>,
) -> Result<Json<CommitStatus>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    Ok(Json(state.engine.restore_snapshot(generation).await?))
}

pub async fn online_clients(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<DhcpLeaseEntry>>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let cfg = state.engine.active_config();
    let lease_path = state.lease_path.clone();
    let clients = tokio::task::spawn_blocking(move || {
        read_online_clients(&lease_path, Path::new("/proc/net/arp"), &cfg)
    })
    .await
    .map_err(|e| CoreError::Transaction(e.to_string()))?;
    Ok(Json(clients))
}

#[derive(Serialize, TS)]
#[ts(export)]
pub struct ConntrackKillResponse {
    pub deleted: u32,
}

pub async fn list_conntrack(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<ConntrackEntry>>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let entries = read_conntrack_table(state.dry_run).await?;
    Ok(Json(entries))
}

pub async fn kill_conntrack(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ConntrackKillRequest>,
) -> Result<Json<ConntrackKillResponse>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let deleted = kill_conntrack_flow(&req, state.dry_run).await?;
    Ok(Json(ConntrackKillResponse { deleted }))
}

pub async fn hardware_health(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<HardwareHealthSnapshot>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let snap = collect_hardware_health(state.dry_run).await?;
    Ok(Json(snap))
}

pub async fn generate_wireguard_keypair(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<WireGuardKeypairResponse>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let pair = svc_gen_wg_keypair();
    Ok(Json(WireGuardKeypairResponse {
        private_key: pair.private_key,
        public_key: pair.public_key,
    }))
}

pub async fn service_statuses(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<SystemdUnitStatus>>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    Ok(Json(state.engine.service_statuses().await?))
}

pub async fn send_wol(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<WolRequest>,
) -> Result<Json<WolResult>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let res = send_wol_packet(&req, state.dry_run)
        .await
        .map_err(|e| ApiError(CoreError::Transaction(e.to_string())))?;
    Ok(Json(res))
}

#[derive(Serialize, TS)]
#[ts(export)]
pub struct RedialWanResponse {
    pub ok: bool,
    pub wan_name: String,
    pub message: String,
}

pub async fn redial_wan(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(name): AxumPath<String>,
) -> Result<Json<RedialWanResponse>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let redialed = state.engine.redial_pppoe(&name).await?;
    let message = if state.dry_run {
        format!("dry-run: simulated PPPoE redial for WAN '{name}'")
    } else if redialed {
        format!("restarted PPPoE session for WAN '{name}'")
    } else {
        format!("WAN '{name}' has no active PPPoE session")
    };
    Ok(Json(RedialWanResponse {
        ok: state.dry_run || redialed,
        wan_name: name,
        message,
    }))
}
