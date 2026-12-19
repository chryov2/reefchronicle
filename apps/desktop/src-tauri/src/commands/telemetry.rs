use std::path::PathBuf;

use dive_telemetry::TelemetrySample;
use serde_json::json;
use tauri::State;

use crate::db::provenance::{self, NewEvent};
use crate::db::telemetry::{self as repo, Alignment, TelemetryStreamRecord};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::telemetry::{self, ImportResult, VideoProfile};

#[tauri::command]
pub async fn import_telemetry_file(
    state: State<'_, AppState>,
    dive_id: String,
    path: String,
    overwrite: Option<bool>,
) -> AppResult<ImportResult> {
    let db = state.db.clone();
    let paths = state.paths.clone();
    tokio::task::spawn_blocking(move || {
        telemetry::import_file(
            &db,
            &paths,
            &dive_id,
            &PathBuf::from(path),
            overwrite.unwrap_or(false),
        )
    })
    .await
    .map_err(|e| AppError::internal(format!("import task: {e}")))?
}

/// Pulls GoPro GPMF (GPS, camera temperature) out of a video. Returns null when absent.
#[tauri::command]
pub async fn extract_video_telemetry(
    state: State<'_, AppState>,
    media_id: String,
) -> AppResult<Option<ImportResult>> {
    let ffmpeg = state.ffmpeg.read().await.clone();
    let ffmpeg = ffmpeg.ok_or_else(|| AppError::Ffmpeg("FFmpeg is not available".into()))?;
    telemetry::extract_from_asset(&state.db, &state.paths, &ffmpeg, &media_id).await
}

#[tauri::command]
pub async fn list_telemetry(
    state: State<'_, AppState>,
    dive_id: String,
) -> AppResult<Vec<TelemetryStreamRecord>> {
    repo::list_for_dive(&state.db, &dive_id)
}

#[tauri::command]
pub async fn telemetry_profile(
    state: State<'_, AppState>,
    stream_id: String,
    max_hz: Option<f64>,
) -> AppResult<Vec<TelemetrySample>> {
    telemetry::stream_profile(&state.db, &stream_id, max_hz.unwrap_or(1.0))
}

/// Streams aligned to a video, re-timed to the video clock (for the timeline charts).
#[tauri::command]
pub async fn media_telemetry(
    state: State<'_, AppState>,
    media_id: String,
    max_hz: Option<f64>,
) -> AppResult<Vec<VideoProfile>> {
    telemetry::video_profiles(&state.db, &media_id, max_hz.unwrap_or(1.0))
}

#[tauri::command]
pub async fn set_telemetry_alignment(
    state: State<'_, AppState>,
    media_id: String,
    stream_id: String,
    offset_s: f64,
) -> AppResult<Alignment> {
    if !offset_s.is_finite() {
        return Err(AppError::Invalid("offset must be a finite number".into()));
    }
    let a = repo::upsert_alignment(&state.db, &media_id, &stream_id, offset_s, "MANUAL")?;
    provenance::record(
        &state.db,
        NewEvent::user("MEDIA", &media_id, "TELEMETRY_ALIGNED")
            .details(json!({ "stream_id": stream_id, "offset_s": offset_s, "method": "MANUAL" })),
    )?;
    Ok(a)
}

/// Clock-based offset suggestion; null when the video or stream has no absolute time.
#[tauri::command]
pub async fn suggest_telemetry_alignment(
    state: State<'_, AppState>,
    media_id: String,
    stream_id: String,
) -> AppResult<Option<f64>> {
    telemetry::suggest_offset(&state.db, &media_id, &stream_id)
}

#[tauri::command]
pub async fn apply_telemetry_to_dive(
    state: State<'_, AppState>,
    stream_id: String,
    overwrite: bool,
) -> AppResult<(Vec<String>, Vec<String>)> {
    let rec = repo::get(&state.db, &stream_id)?;
    let dive_id = rec
        .dive_id
        .clone()
        .ok_or_else(|| AppError::Invalid("stream is not attached to a dive".into()))?;
    let stream = telemetry::load_stream(&rec)?;
    telemetry::apply_summary(&state.db, &dive_id, &rec, &stream, overwrite)
}

#[tauri::command]
pub async fn delete_telemetry(state: State<'_, AppState>, stream_id: String) -> AppResult<()> {
    repo::remove(&state.db, &stream_id)?;
    provenance::record(
        &state.db,
        NewEvent::user("TELEMETRY", &stream_id, "REMOVED"),
    )?;
    Ok(())
}
