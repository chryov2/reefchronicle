use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, State};

use super::allow_asset;
use crate::db::media;
use crate::db::models::{MediaAsset, ProvenanceEvent};
use crate::db::provenance::{self, NewEvent};
use crate::error::{AppError, AppResult};
use crate::jobs::ingest;
use crate::media::color::{self, ColorLevels};
use crate::media::ffmpeg::Ffmpeg;
use crate::state::AppState;

#[tauri::command]
pub async fn list_media(
    state: State<'_, AppState>,
    dive_id: Option<String>,
) -> AppResult<Vec<MediaAsset>> {
    media::list(&state.db, dive_id.as_deref())
}

#[tauri::command]
pub async fn get_media(state: State<'_, AppState>, id: String) -> AppResult<MediaAsset> {
    media::get(&state.db, &id)
}

/// Raw ffprobe output for the "technical details" panel.
#[tauri::command]
pub async fn media_probe(state: State<'_, AppState>, id: String) -> AppResult<Value> {
    let raw = media::probe_json(&state.db, &id)?;
    Ok(raw
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null))
}

#[tauri::command]
pub async fn media_provenance(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<Vec<ProvenanceEvent>> {
    provenance::for_subject(&state.db, "MEDIA", &id)
}

#[tauri::command]
pub async fn assign_media_dive(
    state: State<'_, AppState>,
    id: String,
    dive_id: Option<String>,
) -> AppResult<MediaAsset> {
    media::assign_dive(&state.db, &id, dive_id.as_deref())?;
    crate::db::analysis::set_encounter_dive(&state.db, &id, dive_id.as_deref())?;
    // Camera telemetry extracted from this file follows it to the new dive.
    for stream in crate::db::telemetry::list_for_media(&state.db, &id)? {
        crate::db::telemetry::set_dive(&state.db, &stream.id, dive_id.as_deref())?;
    }
    provenance::record(
        &state.db,
        NewEvent::user("MEDIA", &id, "EDITED").details(json!({ "dive_id": dive_id })),
    )?;
    media::get(&state.db, &id)
}

#[tauri::command]
pub async fn set_media_sharing(
    state: State<'_, AppState>,
    id: String,
    visibility: Option<String>,
    share_thumbnail: Option<bool>,
    share_clips: Option<bool>,
) -> AppResult<MediaAsset> {
    if let Some(v) = &visibility
        && !crate::VISIBILITY_LEVELS.contains(&v.as_str())
    {
        return Err(AppError::Invalid(format!("unknown visibility {v}")));
    }
    media::set_sharing(
        &state.db,
        &id,
        visibility.as_deref(),
        share_thumbnail,
        share_clips,
    )?;
    provenance::record(
        &state.db,
        NewEvent::user("MEDIA", &id, "VISIBILITY_CHANGED").details(json!({
            "visibility": visibility, "share_thumbnail": share_thumbnail, "share_clips": share_clips
        })),
    )?;
    media::get(&state.db, &id)
}

/// Removes the library record. The original file is never deleted; derived files are.
#[tauri::command]
pub async fn remove_media(state: State<'_, AppState>, id: String) -> AppResult<()> {
    media::remove(&state.db, &id)?;
    let dir = state.paths.asset_dir(&id);
    if dir.exists() && state.paths.is_inside(&dir) {
        let _ = tokio::fs::remove_dir_all(&dir).await;
    }
    provenance::record(
        &state.db,
        NewEvent::user("MEDIA", &id, "REMOVED_FROM_LIBRARY"),
    )?;
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct RelinkResult {
    pub asset: MediaAsset,
    /// True when the new file's size matched the record (hash is re-verified by the ingest job).
    pub size_matches: bool,
}

#[tauri::command]
pub async fn relink_media(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    new_path: String,
) -> AppResult<RelinkResult> {
    let asset = media::get(&state.db, &id)?;
    let p = PathBuf::from(&new_path);
    let meta = tokio::fs::metadata(&p)
        .await
        .map_err(|_| AppError::NotFound(format!("{new_path} does not exist")))?;
    let size_matches = meta.len() as i64 == asset.file_size_bytes;
    let canonical = std::fs::canonicalize(&p).unwrap_or(p.clone());
    media::relink(
        &state.db,
        &id,
        &canonical.to_string_lossy(),
        meta.len() as i64,
    )?;
    provenance::record(
        &state.db,
        NewEvent::user("MEDIA", &id, "RELINKED").details(json!({
            "from": asset.original_path, "to": canonical.to_string_lossy(), "size_matches": size_matches
        })),
    )?;
    allow_asset(&app, &canonical);
    // Re-verify the fingerprint and regenerate anything missing.
    state.jobs.enqueue(
        ingest::KIND,
        Some("MEDIA"),
        Some(&id),
        json!({ "force": !size_matches }),
    )?;
    Ok(RelinkResult {
        asset: media::get(&state.db, &id)?,
        size_matches,
    })
}

#[derive(Debug, Serialize)]
pub struct FileCheck {
    pub id: String,
    pub original_path: String,
    pub file_status: String,
}

/// Marks assets whose originals have gone missing (unplugged drive, moved files).
#[tauri::command]
pub async fn verify_media_files(state: State<'_, AppState>) -> AppResult<Vec<FileCheck>> {
    let mut out = Vec::new();
    for (id, path) in media::all_paths(&state.db)? {
        let exists = Path::new(&path).exists();
        let status = if exists { "OK" } else { "MISSING" };
        media::set_file_status(&state.db, &id, status)?;
        out.push(FileCheck {
            id,
            original_path: path,
            file_status: status.into(),
        });
    }
    Ok(out)
}

/// Re-runs hashing/thumbnails/proxy for an asset (e.g. after a failed encode).
#[tauri::command]
pub async fn regenerate_media(
    state: State<'_, AppState>,
    id: String,
    force: Option<bool>,
) -> AppResult<String> {
    media::get(&state.db, &id)?;
    let job = state.jobs.enqueue(
        ingest::KIND,
        Some("MEDIA"),
        Some(&id),
        json!({ "force": force.unwrap_or(true) }),
    )?;
    Ok(job.id)
}

/// Keep a detected duplicate as its own library entry (e.g. intentionally re-imported).
#[tauri::command]
pub async fn keep_duplicate_media(state: State<'_, AppState>, id: String) -> AppResult<MediaAsset> {
    let asset = media::get(&state.db, &id)?;
    if asset.import_status != "DUPLICATE" {
        return Err(AppError::Conflict(
            "asset is not marked as a duplicate".into(),
        ));
    }
    media::set_import_status(&state.db, &id, "READY", asset.duplicate_of.as_deref())?;
    media::set_proxy(&state.db, &id, "PENDING", None)?;
    provenance::record(&state.db, NewEvent::user("MEDIA", &id, "DUPLICATE_KEPT"))?;
    state
        .jobs
        .enqueue(ingest::KIND, Some("MEDIA"), Some(&id), json!({}))?;
    media::get(&state.db, &id)
}

/// Per-moment colour levels for the player's "clear water" view (from the filmstrip; empty
/// when the clip has none yet). The video itself is never modified.
#[tauri::command]
pub async fn media_color_levels(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<Vec<ColorLevels>> {
    let asset = media::get(&state.db, &id)?;
    let (Some(strip), Some(duration)) = (asset.filmstrip_path.as_deref(), asset.duration_s) else {
        return Ok(Vec::new());
    };
    let Some(ffmpeg) = state.ffmpeg.read().await.clone() else {
        return Ok(Vec::new());
    };
    const TILE_PX: u32 = 64;
    let tiles = ingest::FILMSTRIP_FRAMES;
    let (rgb, height) = ffmpeg.decode_rgb(Path::new(strip), tiles * TILE_PX).await?;
    Ok(color::tile_levels(
        &rgb,
        (tiles * TILE_PX) as usize,
        height,
        tiles as usize,
        Ffmpeg::filmstrip_interval(duration.max(0.1), tiles),
    ))
}
