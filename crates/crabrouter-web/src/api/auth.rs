use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Json;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use crabrouter_core::{CoreError, generate_random_token};
use serde::Serialize;

use crate::AppState;

const WS_TICKET_TTL: Duration = Duration::from_secs(30);
const MAX_WS_TICKETS: usize = 64;

#[derive(Clone, Default)]
pub struct WsTicketStore {
    tickets: Arc<Mutex<HashMap<String, Instant>>>,
}

impl WsTicketStore {
    pub fn issue(&self) -> Result<String, ApiError> {
        let token = generate_random_token()?;
        let now = Instant::now();
        let mut guard = self
            .tickets
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.retain(|_, exp| *exp > now);
        if guard.len() >= MAX_WS_TICKETS
            && let Some(oldest_key) = guard
                .iter()
                .min_by_key(|(_, exp)| *exp)
                .map(|(k, _)| k.clone())
        {
            guard.remove(&oldest_key);
        }
        guard.insert(token.clone(), now + WS_TICKET_TTL);
        Ok(token)
    }

    pub fn consume(&self, ticket: &str) -> bool {
        let trimmed = ticket.trim();
        if trimmed.is_empty() {
            return false;
        }
        let now = Instant::now();
        let mut guard = self
            .tickets
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.retain(|_, exp| *exp > now);
        guard.remove(trimmed).is_some_and(|exp| exp > now)
    }
}

#[derive(Serialize)]
pub struct ErrorBody {
    pub error: String,
}

pub struct ApiError(pub CoreError);

impl From<CoreError> for ApiError {
    fn from(err: CoreError) -> Self {
        Self(err)
    }
}

impl From<crabrouter_services::ServiceError> for ApiError {
    fn from(err: crabrouter_services::ServiceError) -> Self {
        Self(CoreError::Service(err))
    }
}

impl From<crabrouter_net::NetError> for ApiError {
    fn from(err: crabrouter_net::NetError) -> Self {
        Self(CoreError::Net(err))
    }
}

impl From<crabrouter_model::ModelError> for ApiError {
    fn from(err: crabrouter_model::ModelError) -> Self {
        Self(CoreError::Model(err))
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let code = match &self.0 {
            CoreError::Model(_) | CoreError::Transaction(_) => StatusCode::BAD_REQUEST,
            CoreError::Auth(_) => StatusCode::UNAUTHORIZED,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        (
            code,
            Json(ErrorBody {
                error: self.0.to_string(),
            }),
        )
            .into_response()
    }
}

fn extract_bearer_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|auth| auth.strip_prefix("Bearer "))
        .map(|tok| tok.trim().to_string())
        .filter(|tok| !tok.is_empty())
}

fn extract_cookie_token(headers: &HeaderMap) -> Option<String> {
    let cookie_hdr = headers.get(header::COOKIE).and_then(|v| v.to_str().ok())?;
    for part in cookie_hdr.split(';') {
        let trimmed = part.trim();
        if let Some(val) = trimmed.strip_prefix("crabrouter_session=") {
            let v = val.trim();
            if !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

pub(crate) fn extract_token(headers: &HeaderMap) -> Option<String> {
    extract_bearer_token(headers).or_else(|| extract_cookie_token(headers))
}

pub fn require_auth_if_initialized(state: &AppState, headers: &HeaderMap) -> Result<(), ApiError> {
    let initialized = state.engine.db().is_initialized()?;
    if !initialized {
        return Ok(());
    }
    require_strict_auth(state, headers)
}

pub(crate) fn require_strict_auth(state: &AppState, headers: &HeaderMap) -> Result<(), ApiError> {
    let Some(token) = extract_token(headers) else {
        return Err(ApiError(CoreError::Auth(
            "authentication required".to_string(),
        )));
    };
    if state.engine.db().verify_session_token(&token)? {
        Ok(())
    } else {
        Err(ApiError(CoreError::Auth(
            "invalid or expired session".to_string(),
        )))
    }
}

pub async fn strict_auth_middleware(
    State(state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Result<Response, ApiError> {
    require_strict_auth(&state, req.headers())?;
    let is_mutating = matches!(
        *req.method(),
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    );
    let using_cookie = extract_bearer_token(req.headers()).is_none()
        && extract_cookie_token(req.headers()).is_some();
    if is_mutating
        && using_cookie
        && let Err(resp) = validate_same_origin_if_present(req.headers())
    {
        return Ok(*resp);
    }
    Ok(next.run(req).await)
}

fn origin_matches_host(origin: &str, host: &str) -> bool {
    let stripped = origin
        .trim()
        .strip_prefix("https://")
        .or_else(|| origin.trim().strip_prefix("http://"))
        .map(|s| s.trim_end_matches('/'));
    stripped.is_some_and(|o| o.eq_ignore_ascii_case(host.trim()))
}

fn forbidden_response(msg: &str) -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(ErrorBody {
            error: msg.to_string(),
        }),
    )
        .into_response()
}

fn validate_same_origin_if_present(headers: &HeaderMap) -> Result<(), Box<Response>> {
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok());
    if let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok())
        && !host.is_some_and(|h| origin_matches_host(origin, h))
    {
        return Err(Box::new(forbidden_response("cross-origin request blocked")));
    }
    if let Some(sfs) = headers.get("sec-fetch-site").and_then(|v| v.to_str().ok())
        && !matches!(sfs.trim(), "same-origin" | "none")
    {
        return Err(Box::new(forbidden_response("cross-site request blocked")));
    }
    Ok(())
}

/// Validates that a WebSocket upgrade carries an `Origin` header matching `Host`.
pub fn validate_ws_origin(headers: &HeaderMap) -> Result<(), Box<Response>> {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {
        return Err(Box::new(forbidden_response(
            "missing WebSocket Origin header",
        )));
    };
    let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return Err(Box::new(forbidden_response("missing Host header")));
    };
    if !origin_matches_host(origin, host) {
        return Err(Box::new(forbidden_response("WebSocket Origin mismatch")));
    }
    Ok(())
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

/// Requires either the daemon-generated `X-CrabRouter-Hook-Token` or a valid admin session.
pub(crate) fn require_internal_hook_or_auth(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<(), ApiError> {
    if let (Some(expected), Some(provided)) = (
        state.hook_token.as_deref(),
        headers
            .get("x-crabrouter-hook-token")
            .and_then(|v| v.to_str().ok())
            .map(str::trim),
    ) && !expected.is_empty()
        && constant_time_eq(expected, provided)
    {
        return Ok(());
    }
    require_strict_auth(state, headers)
}

fn is_https_request(headers: &HeaderMap) -> bool {
    headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|p| p.trim().eq_ignore_ascii_case("https"))
        || headers
            .get(header::ORIGIN)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|o| o.trim().starts_with("https://"))
}

pub(crate) fn session_cookie_header(token: &str, headers: &HeaderMap) -> String {
    let secure = if is_https_request(headers) {
        "; Secure"
    } else {
        ""
    };
    format!("crabrouter_session={token}; Path=/; HttpOnly; SameSite=Strict{secure}; Max-Age=604800")
}
