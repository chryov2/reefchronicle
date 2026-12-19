use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

use crate::error::{AppError, AppResult};
use crate::gdrive::{self, DriveFile, GoogleConfig};
use crate::jobs::gdrive_jobs;
use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct DriveStatus {
    pub configured: bool,
    pub connected: bool,
    pub message: Option<String>,
}

#[tauri::command]
pub async fn gdrive_status(state: State<'_, AppState>) -> AppResult<DriveStatus> {
    Ok(match GoogleConfig::from_env() {
        Ok(_) => DriveStatus {
            configured: true,
            connected: gdrive::load_tokens(&state.paths.root).is_some(),
            message: None,
        },
        Err(e) => DriveStatus {
            configured: false,
            connected: false,
            message: Some(e.to_string()),
        },
    })
}

#[tauri::command]
pub async fn gdrive_connect(app: AppHandle, state: State<'_, AppState>) -> AppResult<DriveStatus> {
    let cfg = GoogleConfig::from_env()?;
    let tokens = gdrive::login(&cfg, |url| {
        app.opener()
            .open_url(url, None::<&str>)
            .map_err(|e| AppError::internal(format!("cannot open browser: {e}")))
    })
    .await?;
    gdrive::save_tokens(&state.paths.root, &tokens)?;
    gdrive_status(state).await
}

#[tauri::command]
pub async fn gdrive_disconnect(state: State<'_, AppState>) -> AppResult<DriveStatus> {
    let p = gdrive::token_path(&state.paths.root);
    if p.exists() {
        std::fs::remove_file(p)?;
    }
    gdrive_status(state).await
}

#[tauri::command]
pub async fn gdrive_list(
    state: State<'_, AppState>,
    folder_id: Option<String>,
    name: Option<String>,
) -> AppResult<Vec<DriveFile>> {
    let cfg = GoogleConfig::from_env()?;
    let tokens = gdrive::ensure_fresh(&cfg, &state.paths.root).await?;
    gdrive::list_videos(
        &cfg,
        &tokens.access_token,
        folder_id.as_deref(),
        name.as_deref(),
    )
    .await
}

/// Queues downloads; each becomes a normal local import when complete.
#[tauri::command]
pub async fn gdrive_import(
    state: State<'_, AppState>,
    files: Vec<DriveFile>,
    dive_id: Option<String>,
) -> AppResult<Vec<String>> {
    GoogleConfig::from_env()?;
    let mut ids = Vec::new();
    for f in files {
        let job = state.jobs.enqueue(
            gdrive_jobs::KIND,
            Some("GDRIVE"),
            Some(&f.id),
            json!({ "file": f, "dive_id": dive_id }),
        )?;
        ids.push(job.id);
    }
    Ok(ids)
}
