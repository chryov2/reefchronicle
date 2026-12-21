use serde::Deserialize;
use serde_json::{Value, json};
use tauri::State;

use crate::analysis::{self, ReviewRequest};
use crate::db::analysis::{
    self as repo, AnalysisRun, Encounter, Identification, Review, VideoTrack,
};
use crate::db::provenance::{self, NewEvent};
use crate::db::{media, settings};
use crate::error::{AppError, AppResult};
use crate::jobs::worker_jobs;
use crate::state::AppState;
use crate::worker_manager::WorkerStatus;

pub const DEFAULT_CATEGORIES: &[&str] = &[
    "turtle",
    "shark",
    "ray",
    "fish",
    "octopus",
    "jellyfish",
    "crustacean",
    "nudibranch",
    "hard coral",
    "soft coral",
    "branching coral",
    "massive coral",
    "plate coral",
    "sea fan",
    "anemone",
    "algae",
    "restoration structure",
    "marine debris",
    "diver",
];

// ── Worker control ────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn worker_status(state: State<'_, AppState>) -> AppResult<WorkerStatus> {
    Ok(state.worker.status().await)
}

#[tauri::command]
pub async fn worker_health_live(state: State<'_, AppState>) -> AppResult<Value> {
    state.worker.request("health", json!({})).await
}

#[tauri::command]
pub async fn worker_hardware(state: State<'_, AppState>) -> AppResult<Value> {
    state.worker.request("hardware.info", json!({})).await
}

#[tauri::command]
pub async fn worker_models(state: State<'_, AppState>) -> AppResult<Value> {
    state.worker.request("models.list", json!({})).await
}

#[tauri::command]
pub async fn worker_adapters(state: State<'_, AppState>) -> AppResult<Value> {
    state.worker.request("adapters.list", json!({})).await
}

#[tauri::command]
pub async fn worker_restart(state: State<'_, AppState>) -> AppResult<WorkerStatus> {
    state.worker.restart().await?;
    Ok(state.worker.status().await)
}

/// Explicit, bounded model download as a tracked job.
#[tauri::command]
pub async fn install_model(state: State<'_, AppState>, model_id: String) -> AppResult<String> {
    let job = state.jobs.enqueue(
        worker_jobs::MODEL_INSTALL,
        Some("MODEL"),
        Some(&model_id),
        json!({ "model_id": model_id }),
    )?;
    Ok(job.id)
}

// ── Analysis jobs ─────────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct AnalyzeRequest {
    pub media_id: String,
    pub categories: Option<Vec<String>>,
    pub start_s: Option<f64>,
    pub end_s: Option<f64>,
    pub sample_fps: Option<f64>,
    pub max_tracks: Option<i64>,
}

#[tauri::command]
pub async fn analyze_media(
    state: State<'_, AppState>,
    request: AnalyzeRequest,
) -> AppResult<String> {
    let asset = media::get(&state.db, &request.media_id)?;
    if asset.kind != "VIDEO" {
        return Err(AppError::Invalid("only videos can be analyzed".into()));
    }
    if asset.file_status == "MISSING" {
        return Err(AppError::NotFound("the original file is missing".into()));
    }
    if state
        .jobs
        .has_active_for("MEDIA", &asset.id, worker_jobs::ANALYZE)
    {
        return Err(AppError::Conflict(
            "an analysis is already running for this video".into(),
        ));
    }
    let categories = match request.categories {
        Some(c) if !c.is_empty() => c,
        _ => detection_categories(&state).await?,
    };
    let mut params = json!({
        "media_asset_id": asset.id,
        "categories": categories,
    });
    if let Some(v) = request.start_s {
        params["start_s"] = json!(v);
    }
    if let Some(v) = request.end_s {
        params["end_s"] = json!(v);
    }
    if let Some(v) = request.sample_fps {
        params["sample_fps"] = json!(v);
    }
    if let Some(v) = request.max_tracks {
        params["max_tracks"] = json!(v);
    }
    let job = state
        .jobs
        .enqueue(worker_jobs::ANALYZE, Some("MEDIA"), Some(&asset.id), params)?;
    provenance::record(
        &state.db,
        NewEvent::user("MEDIA", &asset.id, "ANALYSIS_REQUESTED")
            .details(json!({ "job_id": job.id })),
    )?;
    Ok(job.id)
}

#[derive(Debug, Deserialize)]
pub struct TrackRequest {
    pub media_id: String,
    pub t_s: f64,
    /// Normalized point `[x, y]` or box `[x, y, w, h]`.
    pub point: Option<[f64; 2]>,
    pub bbox: Option<[f64; 4]>,
    pub category: Option<String>,
    pub start_s: Option<f64>,
    pub end_s: Option<f64>,
}

/// Click-to-track: segments the object at a point/box and follows it through the interval.
#[tauri::command]
pub async fn track_object(state: State<'_, AppState>, request: TrackRequest) -> AppResult<String> {
    let asset = media::get(&state.db, &request.media_id)?;
    if request.point.is_none() && request.bbox.is_none() {
        return Err(AppError::Invalid("a point or box is required".into()));
    }
    let mut seed = json!({ "t_s": request.t_s });
    if let Some(p) = request.point {
        seed["point"] = json!(p);
    }
    if let Some(b) = request.bbox {
        seed["box"] = json!(b);
    }
    let params = json!({
        "media_asset_id": asset.id,
        "seed": seed,
        "start_s": request.start_s,
        "end_s": request.end_s,
        "direction": "both",
        "category": request.category.unwrap_or_else(|| "object".into()),
    });
    let job = state.jobs.enqueue(
        worker_jobs::TRACK_OBJECT,
        Some("MEDIA"),
        Some(&asset.id),
        params,
    )?;
    Ok(job.id)
}

#[tauri::command]
pub async fn analysis_runs(
    state: State<'_, AppState>,
    media_id: String,
) -> AppResult<Vec<AnalysisRun>> {
    repo::runs_for_media(&state.db, &media_id)
}

// ── Encounters and tracks ────────────────────────────────────────────────────

#[tauri::command]
pub async fn list_encounters(
    state: State<'_, AppState>,
    media_id: String,
) -> AppResult<Vec<Encounter>> {
    repo::encounters_for_media(&state.db, &media_id)
}

#[tauri::command]
pub async fn dive_encounters(
    state: State<'_, AppState>,
    dive_id: String,
) -> AppResult<Vec<Encounter>> {
    repo::encounters_for_dive(&state.db, &dive_id)
}

#[tauri::command]
pub async fn get_encounter(state: State<'_, AppState>, id: String) -> AppResult<Encounter> {
    repo::get_encounter(&state.db, &id)
}

#[tauri::command]
pub async fn list_tracks(
    state: State<'_, AppState>,
    media_id: String,
) -> AppResult<Vec<VideoTrack>> {
    repo::tracks_for_media(&state.db, &media_id)
}

/// Per-frame geometry (boxes, polygons, RLE) of one track. JSON only; no pixels.
#[tauri::command]
pub async fn track_geometry(state: State<'_, AppState>, track_id: String) -> AppResult<Value> {
    let track = repo::get_track(&state.db, &track_id)?;
    let raw = tokio::fs::read(&track.geometry_path).await.map_err(|e| {
        AppError::NotFound(format!(
            "track geometry missing ({}): {e}",
            track.geometry_path
        ))
    })?;
    Ok(serde_json::from_slice(&raw)?)
}

#[tauri::command]
pub async fn review_identification(
    state: State<'_, AppState>,
    request: ReviewRequest,
) -> AppResult<Encounter> {
    analysis::review_identification(&state.db, &request)
}

/// Unreviewed encounters of the same video that look like this one, most similar first.
#[tauri::command]
pub async fn find_lookalikes(
    state: State<'_, AppState>,
    encounter_id: String,
) -> AppResult<Vec<crate::lookalikes::LookAlike>> {
    crate::lookalikes::find_lookalikes(&state.db, &encounter_id)
}

/// The person applies the name they gave `from_id` to the look-alikes they ticked.
#[tauri::command]
pub async fn apply_identification(
    state: State<'_, AppState>,
    from_id: String,
    to_ids: Vec<String>,
    reviewer_role: Option<String>,
) -> AppResult<Vec<Encounter>> {
    crate::lookalikes::apply_identification(&state.db, &from_id, &to_ids, reviewer_role.as_deref())
}

#[tauri::command]
pub async fn identification_history(
    state: State<'_, AppState>,
    encounter_id: String,
) -> AppResult<Vec<Identification>> {
    repo::identification_history(&state.db, "ENCOUNTER", &encounter_id)
}

#[tauri::command]
pub async fn encounter_reviews(
    state: State<'_, AppState>,
    encounter_id: String,
) -> AppResult<Vec<Review>> {
    repo::reviews_for(&state.db, "ENCOUNTER", &encounter_id)
}

#[tauri::command]
pub async fn set_encounter_notes(
    state: State<'_, AppState>,
    id: String,
    notes: Option<String>,
) -> AppResult<Encounter> {
    repo::set_encounter_notes(&state.db, &id, notes.as_deref())?;
    provenance::record(&state.db, NewEvent::user("ENCOUNTER", &id, "EDITED"))?;
    repo::get_encounter(&state.db, &id)
}

#[tauri::command]
pub async fn set_encounter_passport(
    state: State<'_, AppState>,
    id: String,
    added: bool,
) -> AppResult<Encounter> {
    repo::set_encounter_passport(&state.db, &id, added)?;
    provenance::record(
        &state.db,
        NewEvent::user(
            "ENCOUNTER",
            &id,
            if added {
                "PASSPORT_ADDED"
            } else {
                "PASSPORT_REMOVED"
            },
        ),
    )?;
    repo::get_encounter(&state.db, &id)
}

#[tauri::command]
pub async fn delete_encounter(state: State<'_, AppState>, id: String) -> AppResult<()> {
    repo::delete_encounter(&state.db, &id)?;
    provenance::record(&state.db, NewEvent::user("ENCOUNTER", &id, "DELETED"))?;
    Ok(())
}

// ── Detection categories (user configurable) ─────────────────────────────────

async fn detection_categories(state: &AppState) -> AppResult<Vec<String>> {
    Ok(settings::get(&state.db, "detection_categories")?
        .and_then(|v| serde_json::from_value::<Vec<String>>(v).ok())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| DEFAULT_CATEGORIES.iter().map(|s| s.to_string()).collect()))
}

#[tauri::command]
pub async fn get_detection_categories(state: State<'_, AppState>) -> AppResult<Vec<String>> {
    detection_categories(&state).await
}

#[tauri::command]
pub async fn set_detection_categories(
    state: State<'_, AppState>,
    categories: Vec<String>,
) -> AppResult<Vec<String>> {
    let cleaned: Vec<String> = categories
        .into_iter()
        .map(|c| c.trim().to_lowercase())
        .filter(|c| !c.is_empty())
        .collect();
    settings::set(&state.db, "detection_categories", &json!(cleaned))?;
    detection_categories(&state).await
}

#[tauri::command]
pub async fn reclassify_encounter(
    state: State<'_, AppState>,
    id: String,
    kind: String,
    rationale: Option<String>,
) -> AppResult<Encounter> {
    analysis::reclassify_encounter(&state.db, &id, &kind, rationale.as_deref())
}
