use std::time::Duration;

use axum::Json;
use axum::extract::ws::{Message, WebSocket};
use axum::extract::{State, WebSocketUpgrade};
use axum::http::HeaderMap;
use axum::response::Response;
use crabrouter_core::CoreError;
use serde::{Deserialize, Serialize};
use tokio::process::Command;
use ts_rs::TS;

use crate::AppState;
use crate::api::auth::{ApiError, require_auth_if_initialized, validate_ws_origin};
use crate::logs::LogEvent;

#[derive(Deserialize, TS)]
#[ts(export)]
pub struct PingRequest {
    pub host: String,
    pub count: Option<u8>,
}

#[derive(Deserialize, TS)]
#[ts(export)]
pub struct TracerouteRequest {
    pub host: String,
}

#[derive(Deserialize, TS)]
#[ts(export)]
pub struct Iperf3Request {
    pub server: String,
    pub port: Option<u16>,
    pub duration_secs: Option<u8>,
    pub reverse: Option<bool>,
}

#[derive(Serialize, TS)]
#[ts(export)]
pub struct DiagCommandResult {
    pub ok: bool,
    pub command: String,
    pub exit_code: Option<i32>,
    pub output: String,
}

pub async fn diag_ping(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<PingRequest>,
) -> Result<Json<DiagCommandResult>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let host = validate_diag_host(&req.host)?;
    let count = req.count.unwrap_or(4).clamp(1, 10);
    let count_str = count.to_string();
    let cmd_str = format!("ping -c {count_str} -W 2 {host}");
    let res = run_diag_command("ping", &["-c", &count_str, "-W", "2", &host], &cmd_str).await;
    Ok(Json(res))
}

pub async fn diag_traceroute(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<TracerouteRequest>,
) -> Result<Json<DiagCommandResult>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let host = validate_diag_host(&req.host)?;
    let cmd_str = format!("traceroute -n -w 2 -m 15 {host}");
    let first = run_diag_command(
        "traceroute",
        &["-n", "-w", "2", "-m", "15", &host],
        &cmd_str,
    )
    .await;
    if first.exit_code.is_none() && first.output.contains("No such file") {
        let fallback_cmd = format!("tracepath -n {host}");
        return Ok(Json(
            run_diag_command("tracepath", &["-n", &host], &fallback_cmd).await,
        ));
    }
    Ok(Json(first))
}

pub async fn diag_iperf3(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<Iperf3Request>,
) -> Result<Json<DiagCommandResult>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let server = validate_diag_host(&req.server)?;
    let port = req.port.unwrap_or(5201);
    let duration = req.duration_secs.unwrap_or(5).clamp(1, 30);
    let port_s = port.to_string();
    let dur_s = duration.to_string();
    let mut args = vec![
        "-c",
        server.as_str(),
        "-p",
        port_s.as_str(),
        "-t",
        dur_s.as_str(),
    ];
    if req.reverse.unwrap_or(false) {
        args.push("-R");
    }
    let cmd_str = format!("iperf3 {}", args.join(" "));
    let res = run_diag_command("iperf3", &args, &cmd_str).await;
    Ok(Json(res))
}

pub async fn diag_logs_snapshot(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<LogEvent>>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    Ok(Json(state.logs.snapshot()))
}

pub async fn diag_logs_ws(
    State(state): State<AppState>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<Response, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    if let Err(resp) = validate_ws_origin(&headers) {
        return Ok(*resp);
    }
    Ok(ws.on_upgrade(move |socket| handle_log_ws(socket, state)))
}

async fn handle_log_ws(mut socket: WebSocket, state: AppState) {
    for entry in state.logs.snapshot() {
        if let Ok(json) = serde_json::to_string(&entry)
            && socket.send(Message::Text(json.into())).await.is_err()
        {
            return;
        }
    }

    let mut rx = state.logs.subscribe();
    loop {
        tokio::select! {
            recv = rx.recv() => {
                if !forward_log_broadcast(&mut socket, recv).await {
                    break;
                }
            }
            msg = socket.recv() => {
                if msg.is_none() || matches!(msg, Some(Ok(Message::Close(_)) | Err(_))) {
                    break;
                }
            }
        }
    }
}

async fn forward_log_broadcast(
    socket: &mut WebSocket,
    recv: Result<LogEvent, tokio::sync::broadcast::error::RecvError>,
) -> bool {
    match recv {
        Ok(entry) => {
            if let Ok(json) = serde_json::to_string(&entry)
                && socket.send(Message::Text(json.into())).await.is_err()
            {
                return false;
            }
            true
        }
        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => true,
        Err(tokio::sync::broadcast::error::RecvError::Closed) => false,
    }
}

fn validate_diag_host(raw: &str) -> Result<String, ApiError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 253
        || trimmed.starts_with('-')
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
    {
        return Err(ApiError(CoreError::Transaction(format!(
            "invalid diagnostic target host '{trimmed}'"
        ))));
    }
    Ok(trimmed.to_string())
}

async fn run_diag_command(bin: &str, args: &[&str], display_cmd: &str) -> DiagCommandResult {
    let mut cmd = Command::new(bin);
    cmd.args(args).kill_on_drop(true);
    let fut = cmd.output();
    match tokio::time::timeout(Duration::from_secs(35), fut).await {
        Ok(Ok(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let combined = match (stdout.trim().is_empty(), stderr.trim().is_empty()) {
                (false, false) => format!("{stdout}\n{stderr}"),
                (false, true) => stdout.into_owned(),
                (true, false) => stderr.into_owned(),
                (true, true) => "(no output)".to_string(),
            };
            DiagCommandResult {
                ok: out.status.success(),
                command: display_cmd.to_string(),
                exit_code: out.status.code(),
                output: combined,
            }
        }
        Ok(Err(err)) => DiagCommandResult {
            ok: false,
            command: display_cmd.to_string(),
            exit_code: None,
            output: format!("failed to execute {bin}: {err}"),
        },
        Err(_) => DiagCommandResult {
            ok: false,
            command: display_cmd.to_string(),
            exit_code: None,
            output: format!("command timed out after 35s: {display_cmd}"),
        },
    }
}
