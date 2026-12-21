//! A person's own annotations: boxes drawn on a frame and timestamped notes.

use serde::Deserialize;
use tauri::{AppHandle, Emitter, State};

use crate::annotations::{self, MediaNote};
use crate::db::analysis::Encounter;
use crate::error::AppResult;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct MarkFrameRequest {
    pub media_id: String,
    pub t_s: f64,
    /// Normalized `[x, y, w, h]`.
    pub bbox: [f64; 4],
    pub category: String,
}

#[tauri::command]
pub async fn mark_frame(
    app: AppHandle,
    state: State<'_, AppState>,
    request: MarkFrameRequest,
) -> AppResult<Encounter> {
    let dir = state.paths.asset_dir(&request.media_id).join("annotations");
    let enc = annotations::mark_frame(
        &state.db,
        &dir,
        &request.media_id,
        request.t_s,
        request.bbox,
        &request.category,
    )?;
    // Best effort: a crop of the drawn box for the encounter card.
    let ffmpeg = state.ffmpeg.read().await.clone();
    let asset = crate::db::media::get(&state.db, &request.media_id)?;
    let source = asset
        .proxy_path
        .clone()
        .filter(|p| std::path::Path::new(p).exists())
        .unwrap_or(asset.original_path.clone());
    let mut enc = enc;
    if let Some(ffmpeg) = ffmpeg {
        let thumb = dir.join(format!("{}.thumb.jpg", enc.id));
        match ffmpeg
            .crop_thumbnail(
                std::path::Path::new(&source),
                &thumb,
                request.t_s,
                request.bbox,
                320,
            )
            .await
        {
            Ok(()) => {
                enc = annotations::set_thumbnail(&state.db, &enc.id, &thumb.to_string_lossy())?;
            }
            Err(e) => log::warn!("annotation thumbnail failed: {e}"),
        }
    }
    let _ = app.emit(
        "analysis:update",
        serde_json::json!({ "media_asset_id": request.media_id }),
    );
    Ok(enc)
}

#[tauri::command]
pub async fn list_media_notes(
    state: State<'_, AppState>,
    media_id: String,
) -> AppResult<Vec<MediaNote>> {
    annotations::list_notes(&state.db, &media_id)
}

#[tauri::command]
pub async fn add_media_note(
    state: State<'_, AppState>,
    media_id: String,
    t_s: f64,
    text: String,
) -> AppResult<MediaNote> {
    annotations::add_note(&state.db, &media_id, t_s, &text)
}

#[tauri::command]
pub async fn update_media_note(
    state: State<'_, AppState>,
    id: String,
    text: String,
) -> AppResult<MediaNote> {
    annotations::update_note(&state.db, &id, &text)
}

#[tauri::command]
pub async fn delete_media_note(state: State<'_, AppState>, id: String) -> AppResult<()> {
    annotations::delete_note(&state.db, &id)
}
