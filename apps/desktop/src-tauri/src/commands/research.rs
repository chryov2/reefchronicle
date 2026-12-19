use serde_json::{Value, json};
use tauri::State;

use crate::db::jobs as job_repo;
use crate::db::models::Job;
use crate::error::{AppError, AppResult};
use crate::jobs::worker_jobs;
use crate::research::{self, ExportResult};
use crate::state::AppState;

#[tauri::command]
pub async fn export_validation_dataset(
    state: State<'_, AppState>,
    project_id: Option<String>,
) -> AppResult<ExportResult> {
    research::export_dataset(&state.db, &state.paths, project_id.as_deref())
}

/// Runs the three-method comparison on a dataset (exported here or prepared by hand).
#[tauri::command]
pub async fn run_validation(
    state: State<'_, AppState>,
    dataset_path: String,
    threshold: Option<i64>,
    gallery: Option<String>,
) -> AppResult<String> {
    let path = std::path::PathBuf::from(&dataset_path);
    if !path.is_file() {
        return Err(AppError::NotFound(format!("{dataset_path} does not exist")));
    }
    let out_dir = path
        .parent()
        .map(|p| p.join("results"))
        .unwrap_or_else(|| research::validation_dir(&state.paths).join("results"));
    let job = state.jobs.enqueue(
        worker_jobs::VALIDATE,
        Some("VALIDATION"),
        None,
        json!({
            "dataset_path": dataset_path,
            "out_dir": out_dir.to_string_lossy(),
            "threshold": threshold.unwrap_or(50),
            "gallery": gallery.unwrap_or_else(|| "earlier".into()),
        }),
    )?;
    Ok(job.id)
}

#[tauri::command]
pub async fn validation_runs(state: State<'_, AppState>) -> AppResult<Vec<Job>> {
    Ok(job_repo::list(&state.db, 200)?
        .into_iter()
        .filter(|j| j.kind == worker_jobs::VALIDATE)
        .collect())
}

#[tauri::command]
pub async fn validation_result(state: State<'_, AppState>, job_id: String) -> AppResult<Value> {
    let job = job_repo::get(&state.db, &job_id)?;
    job.result
        .ok_or_else(|| AppError::NotFound("this validation run has no result yet".into()))
}
