use std::path::Path;
use std::process::Stdio;

use axum::Json;
use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Query, State, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};
use tokio::sync::{Semaphore, SemaphorePermit};
use ts_rs::TS;

use crate::AppState;
use crate::api::{ApiError, ErrorBody, require_auth_if_initialized, validate_ws_origin};

static PTY_SEMAPHORE: Semaphore = Semaphore::const_new(4);

#[derive(Serialize, TS)]
#[ts(export)]
pub struct TerminalTicketResponse {
    pub ticket: String,
}

#[derive(Deserialize)]
pub struct TerminalWsQuery {
    pub ticket: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum TerminalClientFrame {
    Input { data: String },
    Resize { cols: u16, rows: u16 },
}

pub async fn issue_terminal_ticket(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<TerminalTicketResponse>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let ticket = state.ws_tickets.issue()?;
    Ok(Json(TerminalTicketResponse { ticket }))
}

pub async fn terminal_ws(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<TerminalWsQuery>,
    ws: WebSocketUpgrade,
) -> Result<Response, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    if let Err(resp) = validate_ws_origin(&headers) {
        return Ok(*resp);
    }
    let Some(ticket) = query.ticket.as_deref() else {
        return Ok((
            StatusCode::FORBIDDEN,
            Json(ErrorBody {
                error: "missing WebSocket terminal ticket".to_string(),
            }),
        )
            .into_response());
    };
    if !state.ws_tickets.consume(ticket) {
        return Ok((
            StatusCode::FORBIDDEN,
            Json(ErrorBody {
                error: "invalid or expired WebSocket terminal ticket".to_string(),
            }),
        )
            .into_response());
    }
    let Ok(pty_permit) = PTY_SEMAPHORE.try_acquire() else {
        return Ok((
            StatusCode::TOO_MANY_REQUESTS,
            Json(ErrorBody {
                error: "maximum concurrent PTY sessions reached".to_string(),
            }),
        )
            .into_response());
    };
    Ok(ws.on_upgrade(move |socket| handle_terminal_ws(socket, pty_permit)))
}

async fn handle_terminal_ws(mut socket: WebSocket, _permit: SemaphorePermit<'static>) {
    let mut child = match spawn_pty_shell() {
        Ok(c) => c,
        Err(err) => {
            let _ = socket
                .send(Message::Text(
                    format!(
                        "\r\n\x1b[31m[crabrouterd] failed to spawn PTY shell: {err}\x1b[0m\r\n"
                    )
                    .into(),
                ))
                .await;
            return;
        }
    };

    let Some(mut stdin) = child.stdin.take() else {
        return;
    };
    let Some(mut stdout) = child.stdout.take() else {
        return;
    };

    let _ = socket
        .send(Message::Text(
            "\x1b[38;5;208mCrabRouter Interactive PTY Terminal\x1b[0m (connected via WebSocket)\r\n"
                .into(),
        ))
        .await;

    let mut read_buf = [0_u8; 4096];
    loop {
        tokio::select! {
            read_res = stdout.read(&mut read_buf) => {
                if !forward_pty_stdout(&mut socket, read_res, &read_buf).await {
                    break;
                }
            }
            ws_msg = socket.recv() => {
                if !handle_ws_frame(ws_msg, &mut stdin).await {
                    break;
                }
            }
        }
    }

    let _ = child.kill().await;
}

async fn forward_pty_stdout(
    socket: &mut WebSocket,
    read_res: std::io::Result<usize>,
    read_buf: &[u8],
) -> bool {
    match read_res {
        Ok(0) | Err(_) => {
            let _ = socket
                .send(Message::Text(
                    "\r\n\x1b[33m[session closed]\x1b[0m\r\n".into(),
                ))
                .await;
            false
        }
        Ok(n) => {
            let chunk = String::from_utf8_lossy(&read_buf[..n]).into_owned();
            socket.send(Message::Text(chunk.into())).await.is_ok()
        }
    }
}

async fn handle_ws_frame(
    ws_msg: Option<Result<Message, axum::Error>>,
    stdin: &mut tokio::process::ChildStdin,
) -> bool {
    match ws_msg {
        Some(Ok(Message::Text(txt))) => {
            if let Ok(frame) = serde_json::from_str::<TerminalClientFrame>(&txt) {
                match frame {
                    TerminalClientFrame::Input { data } => {
                        if stdin.write_all(data.as_bytes()).await.is_err() {
                            return false;
                        }
                        let _ = stdin.flush().await;
                    }
                    TerminalClientFrame::Resize { cols, rows } => {
                        tracing::debug!(cols, rows, "xterm PTY resize received");
                    }
                }
            } else if stdin.write_all(txt.as_bytes()).await.is_err() {
                return false;
            }
            true
        }
        Some(Ok(Message::Binary(bin))) => stdin.write_all(&bin).await.is_ok(),
        Some(Ok(Message::Close(_)) | Err(_)) | None => false,
        _ => true,
    }
}

fn spawn_pty_shell() -> std::io::Result<Child> {
    let shell = if Path::new("/bin/bash").exists() {
        "/bin/bash -i"
    } else {
        "/bin/sh -i"
    };

    if Path::new("/usr/bin/script").exists() {
        return Command::new("/usr/bin/script")
            .args(["-q", "-f", "-c", shell, "/dev/null"])
            .env("TERM", "xterm-256color")
            .env("COLORTERM", "truecolor")
            .env("COLUMNS", "120")
            .env("LINES", "32")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn();
    }

    let bin = if Path::new("/bin/bash").exists() {
        "/bin/bash"
    } else {
        "/bin/sh"
    };
    Command::new(bin)
        .arg("-i")
        .env("TERM", "xterm-256color")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
}
