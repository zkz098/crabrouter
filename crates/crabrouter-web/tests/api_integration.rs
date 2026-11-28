use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode, header};
use crabrouter_core::{ConfigStore, RouterEngine};
use crabrouter_model::{DomainPolicyRule, RouterConfig};
use crabrouter_net::{
    DryRunNetworkBackend, EbpfEngine, WanStateObserver, spawn_multi_wan_engine,
    spawn_network_event_engine,
};
use crabrouter_services::{
    CrowdSecManager, DdnsManager, DryRunContainerBackend, DryRunSupervisor, TlsCertManager,
};
use crabrouter_web::{AppState, LogHub, WsTicketStore, build_router};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

async fn setup_test_app() -> (Router, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "crabrouter-web-test-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).expect("create temp test dir");
    let cfg_path = dir.join("router.toml");
    let store = ConfigStore::new(&cfg_path);
    let engine = RouterEngine::bootstrap(
        store,
        Arc::new(DryRunNetworkBackend),
        Arc::new(DryRunSupervisor),
    )
    .await
    .expect("bootstrap engine");

    let observer: Arc<dyn WanStateObserver> = Arc::clone(&engine) as Arc<dyn WanStateObserver>;
    let wan_bus = spawn_network_event_engine(Arc::clone(&observer), true);
    let multi_wan = spawn_multi_wan_engine(observer, wan_bus.clone(), true);
    let ebpf = EbpfEngine::new(true);

    let cfg_snapshot = engine.active_config();
    let ddns = DdnsManager::new(&cfg_snapshot, true);
    let tls = TlsCertManager::new(&cfg_snapshot, true);

    let app = build_router(AppState {
        engine,
        wan_bus,
        multi_wan,
        ebpf,
        ddns,
        tls,
        crowdsec: CrowdSecManager::new(true),
        containers: Arc::new(DryRunContainerBackend::new()),
        logs: LogHub::new(),
        lease_path: dir.join("dnsmasq.leases"),
        ota_dir: dir.join("ota"),
        sysupdate_dir: dir.join("sysupdate.d"),
        sysext_dir: dir.join("extensions"),
        dry_run: true,
        hook_token: Some("test-hook-secret".to_string()),
        ws_tickets: WsTicketStore::default(),
    });
    (app, dir)
}

async fn req_json(
    app: &Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(tok) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {tok}"));
    }
    let req = if let Some(b) = body {
        builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(b.to_string()))
            .expect("build json request")
    } else {
        builder.body(Body::empty()).expect("build empty request")
    };
    let resp = app.clone().oneshot(req).await.expect("oneshot response");
    let status = resp.status();
    let bytes = resp
        .into_body()
        .collect()
        .await
        .expect("collect body")
        .to_bytes();
    let json_val = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json_val)
}

async fn assert_pre_init_requires_auth(app: &Router) {
    for (method, path, body) in [
        ("GET", "/api/containers", None),
        ("GET", "/api/ota/status", None),
        ("POST", "/api/sysext/refresh", None),
        ("POST", "/api/terminal/ticket", None),
        ("POST", "/api/config/commit", Some(json!({}))),
    ] {
        let (code, _) = req_json(app, method, path, None, body).await;
        assert_eq!(
            code,
            StatusCode::UNAUTHORIZED,
            "expected 401 pre-init on {method} {path}"
        );
    }
}

#[tokio::test]
async fn setup_auth_commit_confirm_and_history_flow() {
    let (app, dir) = setup_test_app().await;

    let (st, health) = req_json(&app, "GET", "/api/health", None, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(health["status"], "ok");

    let (st, setup) = req_json(&app, "GET", "/api/setup/status", None, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(setup["initialized"], false);

    assert_pre_init_requires_auth(&app).await;
    let token = init_test_admin(&app).await;

    for path in ["/api/config", "/api/interfaces"] {
        let (st, _) = req_json(&app, "GET", path, None, None).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED);
        let (st, _) = req_json(&app, "GET", path, Some(&token), None).await;
        assert_eq!(st, StatusCode::OK);
    }
    let (st, ticket_resp) =
        req_json(&app, "POST", "/api/terminal/ticket", Some(&token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(
        ticket_resp["ticket"]
            .as_str()
            .is_some_and(|t| !t.is_empty())
    );

    let (st, login_resp) = req_json(
        &app,
        "POST",
        "/api/auth/login",
        None,
        Some(json!({ "username": "admin", "password": "correct-horse-battery-staple" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let token2 = login_resp["token"].as_str().expect("login token");

    let (_, cur_cfg_val) = req_json(&app, "GET", "/api/config", Some(token2), None).await;
    let mut next_cfg: RouterConfig = serde_json::from_value(cur_cfg_val).expect("parse cfg");
    next_cfg.system.hostname = "rolled-back-name".to_string();
    let (st, _) = req_json(
        &app,
        "POST",
        "/api/config/commit",
        Some(token2),
        Some(serde_json::to_value(&next_cfg).expect("serialize")),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        req_json(&app, "POST", "/api/config/rollback", Some(token2), None)
            .await
            .0,
        StatusCode::OK
    );

    next_cfg.system.hostname = "confirmed-name".to_string();
    next_cfg.ebpf.enabled = true;
    next_cfg.ebpf.domain_rules.push(DomainPolicyRule {
        domain: "*.example.com".to_string(),
        wan_name: "wan".to_string(),
        tag_id: 1,
    });
    let (st, _) = req_json(
        &app,
        "POST",
        "/api/config/commit",
        Some(token2),
        Some(serde_json::to_value(&next_cfg).expect("serialize")),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        req_json(&app, "POST", "/api/config/confirm", Some(token2), None)
            .await
            .0,
        StatusCode::OK
    );

    let (st, history) = req_json(&app, "GET", "/api/config/history", Some(token2), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_ne!(history.as_array().expect("array").len(), 0);
    assert_eq!(
        req_json(&app, "GET", "/api/config/preview", Some(token2), None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        req_json(&app, "POST", "/api/auth/logout", Some(token2), None)
            .await
            .0,
        StatusCode::NO_CONTENT
    );

    let _ = std::fs::remove_dir_all(&dir);
}

async fn assert_core_status_endpoints(app: &Router, token: &str) {
    for (method, path, body) in [
        ("GET", "/api/status", None),
        ("GET", "/api/services/status", None),
        ("GET", "/api/dns/status", None),
        ("GET", "/api/interfaces", None),
        ("GET", "/api/wans/status", None),
        ("GET", "/api/clients", None),
        ("GET", "/api/conntrack", None),
        ("GET", "/api/hardware/health", None),
        ("GET", "/api/diag/logs", None),
        ("GET", "/api/ota/status", None),
        ("GET", "/api/ddns/status", None),
        ("POST", "/api/ddns/sync", None),
        ("GET", "/api/tls/status", None),
        ("POST", "/api/tls/renew", None),
        ("POST", "/api/wireguard/keypair", None),
        (
            "POST",
            "/api/conntrack/kill",
            Some(json!({
                "family": "ipv4",
                "proto": "tcp",
                "src": "192.168.10.50",
                "dst": "1.1.1.1",
                "sport": 50000,
                "dport": 443
            })),
        ),
    ] {
        let (code, _) = req_json(app, method, path, Some(token), body).await;
        assert_eq!(code, StatusCode::OK, "failed endpoint {method} {path}");
    }
}

#[tokio::test]
async fn multi_wan_ebpf_conntrack_and_status_endpoints() {
    let (app, dir) = setup_test_app().await;
    let token = init_test_admin(&app).await;

    let (_, cur_cfg_val) = req_json(&app, "GET", "/api/config", Some(&token), None).await;
    let mut cfg: RouterConfig = serde_json::from_value(cur_cfg_val).expect("parse cfg");
    cfg.multi_wan.enabled = true;
    cfg.ebpf.enabled = true;
    cfg.ebpf.xdp_guard_enabled = true;
    cfg.ebpf.domain_rules.push(DomainPolicyRule {
        domain: "*.openai.com".to_string(),
        wan_name: "wan".to_string(),
        tag_id: 3,
    });
    cfg.ddns.enabled = true;
    cfg.ddns.domain = "gw.example.com".to_string();
    cfg.acme.enabled = true;
    cfg.acme.domain = "gw.example.com".to_string();
    cfg.acme.email = "ops@example.com".to_string();
    let (st, _) = req_json(
        &app,
        "POST",
        "/api/config/commit",
        Some(&token),
        Some(serde_json::to_value(&cfg).expect("serialize")),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        req_json(&app, "POST", "/api/config/confirm", Some(&token), None)
            .await
            .0,
        StatusCode::OK
    );

    let (st, mw) = req_json(
        &app,
        "POST",
        "/api/wans/multi-wan/probe",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(mw["enabled"], true);
    assert_eq!(
        req_json(
            &app,
            "GET",
            "/api/wans/multi-wan/status",
            Some(&token),
            None
        )
        .await
        .0,
        StatusCode::OK
    );

    let (st, ingest) = req_json(
        &app,
        "POST",
        "/api/ebpf/dns-event",
        Some(&token),
        Some(json!({ "domain": "api.openai.com", "ips": ["104.18.7.192"], "ttl_secs": 300 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(ingest["inserted"], 1);

    let (st, ebpf_st) = req_json(&app, "GET", "/api/ebpf/status", Some(&token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(ebpf_st["active_lpm_entries"], 1);

    assert_core_status_endpoints(&app, &token).await;

    let spa_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/")
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("spa");
    assert_eq!(spa_resp.status(), StatusCode::OK);

    let _ = std::fs::remove_dir_all(&dir);
}

async fn req_json_from_peer(
    app: &Router,
    method: &str,
    uri: &str,
    peer: SocketAddr,
    token: Option<&str>,
    hook_token: Option<&str>,
    body: Value,
) -> StatusCode {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(tok) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {tok}"));
    }
    if let Some(ht) = hook_token {
        builder = builder.header("x-crabrouter-hook-token", ht);
    }
    let mut req = builder
        .body(Body::from(body.to_string()))
        .expect("build peer request");
    req.extensions_mut().insert(ConnectInfo(peer));
    app.clone()
        .oneshot(req)
        .await
        .expect("oneshot response")
        .status()
}

async fn init_test_admin(app: &Router) -> String {
    let (_, cfg) = req_json(app, "GET", "/api/config", None, None).await;
    let init_cfg: RouterConfig = serde_json::from_value(cfg).expect("parse config");
    let (st, init_resp) = req_json(
        app,
        "POST",
        "/api/setup/init",
        None,
        Some(json!({
            "admin_username": "admin",
            "admin_password": "correct-horse-battery-staple",
            "hostname": "lab-router",
            "timezone": "Asia/Shanghai",
            "wan": init_cfg.wans[0],
            "lan": init_cfg.lans[0]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    init_resp["token"]
        .as_str()
        .expect("session token")
        .to_string()
}

#[tokio::test]
async fn internal_callbacks_require_hook_token_or_auth() {
    let (app, dir) = setup_test_app().await;

    let wan_payload = json!({
        "source": "dhcpcd", "wan_name": "wan", "device": "eth0",
        "event": "BOUND", "ip": "203.0.113.10", "gateway": "203.0.113.1", "dns_servers": []
    });
    let dns_payload = json!({
        "domain": "api.openai.com", "ips": ["104.18.7.192"], "ttl_secs": 300
    });

    let lan_peer: SocketAddr = "192.168.10.50:54321".parse().expect("lan peer");
    let loopback_v4: SocketAddr = "127.0.0.1:54321".parse().expect("loopback v4");
    let loopback_v6: SocketAddr = "[::1]:54321".parse().expect("loopback v6");

    // Loopback without hook token or auth must be rejected (prevents host-networked container spoofing).
    for (uri, peer, payload) in [
        ("/api/net/wan-event", loopback_v4, wan_payload.clone()),
        ("/api/ebpf/dns-event", loopback_v6, dns_payload.clone()),
    ] {
        let st = req_json_from_peer(&app, "POST", uri, peer, None, None, payload).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED);
    }

    let token = init_test_admin(&app).await;
    let ht = Some("test-hook-secret");
    for (uri, peer, tok, hook, payload, expected) in [
        (
            "/api/net/wan-event",
            lan_peer,
            None,
            None,
            wan_payload.clone(),
            StatusCode::UNAUTHORIZED,
        ),
        (
            "/api/net/wan-event",
            loopback_v4,
            None,
            ht,
            wan_payload.clone(),
            StatusCode::ACCEPTED,
        ),
        (
            "/api/ebpf/dns-event",
            loopback_v6,
            None,
            ht,
            dns_payload.clone(),
            StatusCode::OK,
        ),
        (
            "/api/net/wan-event",
            lan_peer,
            Some(token.as_str()),
            None,
            wan_payload,
            StatusCode::ACCEPTED,
        ),
        (
            "/api/ebpf/dns-event",
            lan_peer,
            Some(token.as_str()),
            None,
            dns_payload,
            StatusCode::OK,
        ),
    ] {
        let st = req_json_from_peer(&app, "POST", uri, peer, tok, hook, payload).await;
        assert_eq!(st, expected, "unexpected status for {uri} from {peer}");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn container_api_lifecycle_and_mount_security() {
    let (app, dir) = setup_test_app().await;
    let token = init_test_admin(&app).await;

    let (st, info) = req_json(&app, "GET", "/api/containers/info", Some(&token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(info["available"], true);
    assert_eq!(info["runtime"], "podman");

    let (st, list) = req_json(&app, "GET", "/api/containers", Some(&token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(list.as_array().is_some_and(|a| !a.is_empty()));

    let (st, bad_mount) = req_json(
        &app,
        "POST",
        "/api/containers",
        Some(&token),
        Some(json!({
            "name": "evil",
            "image": "alpine:latest",
            "mounts": [{
                "source": "/etc/shadow",
                "target": "/mnt/shadow",
                "read_only": true
            }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    assert!(
        bad_mount["error"]
            .as_str()
            .is_some_and(|m| m.contains("allowed_volume_roots"))
    );

    let (st, created) = req_json(
        &app,
        "POST",
        "/api/containers",
        Some(&token),
        Some(json!({
            "name": "web-demo",
            "image": "alpine:latest",
            "ports": [{
                "host_ip": "0.0.0.0",
                "host_port": 8088,
                "container_port": 80,
                "protocol": "tcp"
            }],
            "mounts": [{
                "source": "/var/lib/crabrouter/volumes/web-demo",
                "target": "/data",
                "read_only": false
            }],
            "start_immediately": false
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(created["ok"], true);
    let cid = created["id"].as_str().expect("container id").to_string();

    let (st, _) = req_json(
        &app,
        "POST",
        &format!("/api/containers/{cid}/start"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, logs) = req_json(
        &app,
        "GET",
        &format!("/api/containers/{cid}/logs?tail=50"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(logs.as_array().is_some_and(|a| !a.is_empty()));

    let (st, _) = req_json(
        &app,
        "POST",
        &format!("/api/containers/{cid}/stop"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, _) = req_json(
        &app,
        "DELETE",
        &format!("/api/containers/{cid}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn container_api_images_networks_and_volumes() {
    let (app, dir) = setup_test_app().await;
    let token = init_test_admin(&app).await;

    let (st, _) = req_json(
        &app,
        "POST",
        "/api/containers/images/pull",
        Some(&token),
        Some(json!({ "reference": "docker.io/library/busybox:latest" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, imgs) = req_json(&app, "GET", "/api/containers/images", Some(&token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(imgs.as_array().is_some_and(|a| {
        a.iter()
            .any(|i| i["repo_tags"] == json!(["docker.io/library/busybox:latest"]))
    }));

    let (st, _) = req_json(
        &app,
        "POST",
        "/api/containers/networks",
        Some(&token),
        Some(json!({
            "name": "lan-macvlan",
            "driver": "macvlan",
            "subnet": "192.168.10.0/24",
            "gateway": "192.168.10.1",
            "parent_interface": "br-lan",
            "internal": false
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, nets) = req_json(&app, "GET", "/api/containers/networks", Some(&token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(
        nets.as_array()
            .is_some_and(|a| a.iter().any(|n| n["name"] == "lan-macvlan"))
    );

    let (st, _) = req_json(
        &app,
        "DELETE",
        "/api/containers/networks/lan-macvlan",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, vols) = req_json(&app, "GET", "/api/containers/volumes", Some(&token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(
        vols.as_array()
            .is_some_and(|a| a.iter().any(|v| v["name"] == "uptime-kuma-data"))
    );

    let (st, _) = req_json(
        &app,
        "DELETE",
        "/api/containers/volumes/uptime-kuma-data",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let _ = std::fs::remove_dir_all(&dir);
}
