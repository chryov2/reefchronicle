use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, State};

use super::{allow_asset, allow_asset_dir};
use crate::db::media::NewMediaAsset;
use crate::db::models::MediaAsset;
use crate::db::provenance::{self, NewEvent};
use crate::db::{media, new_id, settings};
use crate::error::{AppError, AppResult};
use crate::jobs::ingest;
use crate::media::MediaKind;
use crate::state::{AppState, FfmpegStatus};

#[derive(Debug, Serialize)]
pub struct LibraryInfo {
    pub root: String,
    pub db_path: String,
    pub derived_dir: String,
    pub models_dir: String,
    pub ffmpeg: FfmpegStatus,
    pub dive_count: i64,
    pub media_count: i64,
    pub migrations: Vec<String>,
    pub running_jobs: usize,
}

#[tauri::command]
pub async fn library_info(state: State<'_, AppState>) -> AppResult<LibraryInfo> {
    let (dives, media_n) = {
        let conn = state.db.lock();
        let d: i64 = conn.query_row(
            "SELECT COUNT(*) FROM dives WHERE deleted_at IS NULL",
            [],
            |r| r.get(0),
        )?;
        let m: i64 = conn.query_row(
            "SELECT COUNT(*) FROM media_assets WHERE deleted_at IS NULL",
            [],
            |r| r.get(0),
        )?;
        (d, m)
    };
    Ok(LibraryInfo {
        root: state.paths.root.to_string_lossy().into(),
        db_path: state.paths.db_path().to_string_lossy().into(),
        derived_dir: state.paths.derived_dir().to_string_lossy().into(),
        models_dir: state.paths.models_dir().to_string_lossy().into(),
        ffmpeg: state.ffmpeg_status().await,
        dive_count: dives,
        media_count: media_n,
        migrations: state.db.applied_migrations()?,
        running_jobs: state.jobs.running_count(),
    })
}

#[tauri::command]
pub async fn relocate_ffmpeg(state: State<'_, AppState>) -> AppResult<FfmpegStatus> {
    Ok(state.relocate_ffmpeg().await)
}

#[derive(Debug, Serialize)]
pub struct ScannedFile {
    pub path: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub kind: String,
    pub already_imported: bool,
}

/// Lists supported media files under a folder (recursive, e.g. a GoPro card `DCIM/`).
#[tauri::command]
pub async fn scan_folder(state: State<'_, AppState>, path: String) -> AppResult<Vec<ScannedFile>> {
    let root = PathBuf::from(&path);
    if !root.is_dir() {
        return Err(AppError::Invalid(format!("{path} is not a folder")));
    }
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(dir) = stack.pop() {
        let mut entries = match tokio::fs::read_dir(&dir).await {
            Ok(e) => e,
            Err(e) => {
                log::warn!("scan {}: {e}", dir.display());
                continue;
            }
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            // GoPro low-resolution companions (LRV/THM) are not footage.
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase());
            if matches!(ext.as_deref(), Some("lrv") | Some("thm")) {
                continue;
            }
            if let Some(kind) = MediaKind::from_path(&p) {
                let size = entry.metadata().await.map(|m| m.len()).unwrap_or(0);
                let already = media::find_by_path(&state.db, &p.to_string_lossy())?.is_some();
                out.push(ScannedFile {
                    path: p.to_string_lossy().into(),
                    file_name: name,
                    size_bytes: size,
                    kind: kind.as_str().into(),
                    already_imported: already,
                });
            }
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

#[derive(Debug, Deserialize)]
pub struct ImportRequest {
    pub paths: Vec<String>,
    pub dive_id: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub source_ref: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ImportOutcome {
    pub path: String,
    /// imported | already_imported | unsupported | missing | error
    pub status: String,
    pub asset: Option<MediaAsset>,
    pub job_id: Option<String>,
    pub message: Option<String>,
}

#[tauri::command]
pub async fn import_media(
    app: AppHandle,
    state: State<'_, AppState>,
    request: ImportRequest,
) -> AppResult<Vec<ImportOutcome>> {
    let mut outcomes = Vec::with_capacity(request.paths.len());
    for raw in &request.paths {
        outcomes.push(import_one(&app, &state, raw, request.dive_id.as_deref(), &request).await);
    }
    Ok(outcomes)
}

pub(crate) async fn import_one(
    app: &AppHandle,
    state: &AppState,
    raw: &str,
    dive_id: Option<&str>,
    request: &ImportRequest,
) -> ImportOutcome {
    let path = PathBuf::from(raw);
    let outcome = |status: &str,
                   asset: Option<MediaAsset>,
                   job_id: Option<String>,
                   message: Option<String>| ImportOutcome {
        path: raw.to_string(),
        status: status.into(),
        asset,
        job_id,
        message,
    };
    if !path.exists() {
        return outcome("missing", None, None, Some("file does not exist".into()));
    }
    let Some(kind) = MediaKind::from_path(&path) else {
        return outcome(
            "unsupported",
            None,
            None,
            Some("unsupported file type".into()),
        );
    };
    let canonical = std::fs::canonicalize(&path).unwrap_or(path.clone());
    let canonical_str = canonical.to_string_lossy().to_string();
    match media::find_by_path(&state.db, &canonical_str) {
        Ok(Some(existing)) => {
            allow_asset(app, &canonical);
            return outcome("already_imported", Some(existing), None, None);
        }
        Ok(None) => {}
        Err(e) => return outcome("error", None, None, Some(e.to_string())),
    }
    match insert_asset(app, state, &canonical, kind, dive_id, request).await {
        Ok((asset, job_id)) => outcome("imported", Some(asset), Some(job_id), None),
        Err(e) => outcome("error", None, None, Some(e.to_string())),
    }
}

async fn insert_asset(
    app: &AppHandle,
    state: &AppState,
    path: &Path,
    kind: MediaKind,
    dive_id: Option<&str>,
    request: &ImportRequest,
) -> AppResult<(MediaAsset, String)> {
    let meta = tokio::fs::metadata(path).await?;
    let ffmpeg = state.ffmpeg.read().await.clone();
    let (summary, probe_json) = match (&ffmpeg, kind) {
        (Some(ff), _) => {
            let (s, j) = ff.probe(path).await?;
            (s, Some(j))
        }
        (None, MediaKind::Image) => (Default::default(), None),
        (None, MediaKind::Video) => {
            return Err(AppError::Ffmpeg(
                "FFmpeg is required to import video. Install it and retry.".into(),
            ));
        }
    };
    let id = new_id();
    let new = NewMediaAsset {
        dive_id: dive_id.map(str::to_string),
        kind: kind.as_str().into(),
        file_name: path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "unknown".into()),
        file_size_bytes: meta.len() as i64,
        container: summary.container.clone(),
        video_codec: summary.video_codec.clone(),
        audio_codec: summary.audio_codec.clone(),
        width: summary.width,
        height: summary.height,
        fps_num: summary.fps_num,
        fps_den: summary.fps_den,
        duration_s: summary.duration_s,
        recorded_at: summary.recorded_at.clone(),
        camera_make: summary.camera_make.clone(),
        camera_model: summary.camera_model.clone(),
        has_gpmf: summary.has_gpmf,
        gps_latitude: summary.gps_latitude,
        gps_longitude: summary.gps_longitude,
        source: request
            .source
            .clone()
            .unwrap_or_else(|| "LOCAL_FILE".into()),
        source_ref: request.source_ref.clone(),
        original_path: path.to_string_lossy().into(),
        probe_json,
    };
    let asset = media::insert(&state.db, &id, &new)?;
    provenance::record(
        &state.db,
        NewEvent::user("MEDIA", &id, "IMPORTED").details(json!({
            "path": asset.original_path,
            "source": asset.source,
            "camera_make": asset.camera_make,
            "camera_model": asset.camera_model,
            "recorded_at": asset.recorded_at,
            "has_gpmf": asset.has_gpmf,
        })),
    )?;
    allow_asset(app, path);
    let job = state
        .jobs
        .enqueue(ingest::KIND, Some("MEDIA"), Some(&id), json!({}))?;
    Ok((asset, job.id))
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> AppResult<Value> {
    Ok(Value::Object(settings::all(&state.db)?))
}

#[tauri::command]
pub async fn set_setting(state: State<'_, AppState>, key: String, value: Value) -> AppResult<()> {
    settings::set(&state.db, &key, &value)
}

/// Makes every known original and the derived directory loadable by the webview.
pub fn allow_known_assets(app: &AppHandle, state: &AppState) {
    allow_asset_dir(app, &state.paths.root);
    if let Ok(paths) = media::all_paths(&state.db) {
        for (_, p) in paths {
            allow_asset(app, Path::new(&p));
        }
    }
}
