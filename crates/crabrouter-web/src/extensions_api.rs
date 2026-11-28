use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use axum::Json;
use axum::extract::{Multipart, Path as AxumPath, State};
use axum::http::HeaderMap;
use crabrouter_core::CoreError;
use crabrouter_model::{
    AppCatalogEntry, AppInstallRequest, ContainerActionResult, InstalledApp, SysextActionResult,
    SysextRuntimeStatus, builtin_app_catalog, sanitize_sysext_filename,
};
use crabrouter_services::{
    ServiceError, install_catalog_app, list_installed_apps, query_sysext_status, refresh_sysext,
    remove_sysext_image, toggle_catalog_app, uninstall_catalog_app, unmerge_sysext,
};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::AppState;
use crate::api::{ApiError, require_auth_if_initialized};

const MAX_SYSEXT_UPLOAD_BYTES: u64 = 512 * 1024 * 1024;
const MIN_SYSEXT_FREE_BYTES: u64 = 128 * 1024 * 1024;
static SYSEXT_UPLOAD_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

fn map_svc_err(err: ServiceError) -> ApiError {
    match err {
        ServiceError::Render(msg) => ApiError(CoreError::Transaction(msg)),
        other => ApiError(CoreError::Service(other)),
    }
}

/// Returns the curated App Store catalog.
pub async fn apps_catalog(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<AppCatalogEntry>>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    Ok(Json(builtin_app_catalog()))
}

/// Lists installed App Store containers.
pub async fn apps_installed(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<InstalledApp>>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let cfg = &state.engine.active_config().containers;
    let apps = list_installed_apps(state.containers.as_ref(), cfg)
        .await
        .map_err(map_svc_err)?;
    Ok(Json(apps))
}

/// Installs and optionally starts an App Store application.
pub async fn apps_install(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<AppInstallRequest>,
) -> Result<Json<ContainerActionResult>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let cfg = &state.engine.active_config().containers;
    let res = install_catalog_app(state.containers.as_ref(), cfg, &req)
        .await
        .map_err(map_svc_err)?;
    Ok(Json(res))
}

/// Starts an installed App Store application.
pub async fn apps_start(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<ContainerActionResult>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let cfg = &state.engine.active_config().containers;
    let res = toggle_catalog_app(state.containers.as_ref(), cfg, &id, true)
        .await
        .map_err(map_svc_err)?;
    Ok(Json(res))
}

/// Stops an installed App Store application.
pub async fn apps_stop(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<ContainerActionResult>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let cfg = &state.engine.active_config().containers;
    let res = toggle_catalog_app(state.containers.as_ref(), cfg, &id, false)
        .await
        .map_err(map_svc_err)?;
    Ok(Json(res))
}

/// Uninstalls an App Store application container.
pub async fn apps_uninstall(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<ContainerActionResult>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let cfg = &state.engine.active_config().containers;
    let res = uninstall_catalog_app(state.containers.as_ref(), cfg, &id)
        .await
        .map_err(map_svc_err)?;
    Ok(Json(res))
}

/// Returns current `systemd-sysext` status and `.raw` images in `sysext_dir`.
pub async fn sysext_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SysextRuntimeStatus>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    Ok(Json(
        query_sysext_status(&state.sysext_dir, state.dry_run).await,
    ))
}

/// Uploads a `.raw` `systemd-sysext` extension image into `sysext_dir`.
pub async fn sysext_upload(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Result<Json<SysextActionResult>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let _upload_guard = SYSEXT_UPLOAD_LOCK
        .get_or_init(|| tokio::sync::Mutex::new(()))
        .try_lock()
        .map_err(|_| {
            ApiError(CoreError::Transaction(
                "another sysext upload is already in progress".to_string(),
            ))
        })?;

    tokio::fs::create_dir_all(&state.sysext_dir)
        .await
        .map_err(|e| ApiError(CoreError::Io(e)))?;
    ensure_sysext_disk_space(&state.sysext_dir).await?;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| ApiError(CoreError::Transaction(format!("multipart error: {e}"))))?
    {
        let Some(raw_name) = field.file_name().map(ToString::to_string) else {
            continue;
        };
        let filename = sanitize_sysext_filename(&raw_name)
            .map_err(|e| ApiError(CoreError::Transaction(e.to_string())))?;
        stream_sysext_field_to_disk(&state.sysext_dir, &filename, field).await?;
        return Ok(Json(SysextActionResult {
            ok: true,
            action: "upload".to_string(),
            message: format!("uploaded {filename}"),
        }));
    }

    Err(ApiError(CoreError::Transaction(
        "no .raw extension file found in multipart upload".to_string(),
    )))
}

async fn ensure_sysext_disk_space(sysext_dir: &Path) -> Result<(), ApiError> {
    let mut cmd = Command::new("df");
    cmd.args(["-B1", "--output=avail"])
        .arg(sysext_dir)
        .kill_on_drop(true);
    let Ok(Ok(out)) = tokio::time::timeout(Duration::from_secs(5), cmd.output()).await else {
        return Ok(());
    };
    if !out.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    if let Some(avail) = text
        .lines()
        .nth(1)
        .and_then(|s| s.trim().parse::<u64>().ok())
        && avail < MIN_SYSEXT_FREE_BYTES
    {
        return Err(ApiError(CoreError::Transaction(format!(
            "insufficient disk space for sysext upload ({avail} bytes available)"
        ))));
    }
    Ok(())
}

async fn stream_sysext_field_to_disk(
    sysext_dir: &Path,
    filename: &str,
    mut field: axum::extract::multipart::Field<'_>,
) -> Result<(), ApiError> {
    let target = sysext_dir.join(filename);
    let tmp = sysext_dir.join(format!(".{filename}.{}.uploading", std::process::id()));
    let _ = tokio::fs::remove_file(&tmp).await;
    let mut file = tokio::fs::File::create(&tmp)
        .await
        .map_err(|e| ApiError(CoreError::Io(e)))?;
    let mut total_bytes = 0_u64;

    loop {
        let chunk = match field.chunk().await {
            Ok(Some(c)) => c,
            Ok(None) => break,
            Err(err) => {
                let _ = tokio::fs::remove_file(&tmp).await;
                return Err(ApiError(CoreError::Transaction(format!(
                    "upload chunk error: {err}"
                ))));
            }
        };
        total_bytes = total_bytes.saturating_add(chunk.len() as u64);
        if total_bytes > MAX_SYSEXT_UPLOAD_BYTES {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(ApiError(CoreError::Transaction(format!(
                "sysext image exceeds maximum allowed size ({MAX_SYSEXT_UPLOAD_BYTES} bytes)"
            ))));
        }
        if let Err(err) = file.write_all(&chunk).await {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(ApiError(CoreError::Io(err)));
        }
    }

    if let Err(err) = file.sync_all().await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(ApiError(CoreError::Io(err)));
    }
    if let Err(err) = tokio::fs::rename(&tmp, &target).await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(ApiError(CoreError::Io(err)));
    }
    Ok(())
}

/// Runs `systemd-sysext refresh` to activate uploaded extensions.
pub async fn sysext_refresh(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SysextActionResult>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let res = refresh_sysext(state.dry_run).await.map_err(map_svc_err)?;
    Ok(Json(res))
}

/// Runs `systemd-sysext unmerge` to deactivate all active extensions.
pub async fn sysext_unmerge(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SysextActionResult>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let res = unmerge_sysext(state.dry_run).await.map_err(map_svc_err)?;
    Ok(Json(res))
}

/// Deletes a `.raw` extension image from `sysext_dir`.
pub async fn sysext_delete(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(name): AxumPath<String>,
) -> Result<Json<SysextActionResult>, ApiError> {
    require_auth_if_initialized(&state, &headers)?;
    let res = remove_sysext_image(&state.sysext_dir, &name, state.dry_run)
        .await
        .map_err(map_svc_err)?;
    Ok(Json(res))
}
