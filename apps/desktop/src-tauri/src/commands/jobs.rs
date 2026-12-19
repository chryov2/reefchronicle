use tauri::State;

use crate::db::jobs;
use crate::db::models::Job;
use crate::error::AppResult;
use crate::state::AppState;

#[tauri::command]
pub async fn list_jobs(state: State<'_, AppState>, limit: Option<i64>) -> AppResult<Vec<Job>> {
    jobs::list(&state.db, limit.unwrap_or(100))
}

#[tauri::command]
pub async fn jobs_for_subject(
    state: State<'_, AppState>,
    subject_type: String,
    subject_id: String,
) -> AppResult<Vec<Job>> {
    jobs::list_for_subject(&state.db, &subject_type, &subject_id)
}

#[tauri::command]
pub async fn cancel_job(state: State<'_, AppState>, id: String) -> AppResult<Job> {
    state.jobs.cancel(&id)
}

#[tauri::command]
pub async fn retry_job(state: State<'_, AppState>, id: String) -> AppResult<Job> {
    state.jobs.retry(&id)
}

#[tauri::command]
pub async fn clear_finished_jobs(state: State<'_, AppState>) -> AppResult<usize> {
    jobs::clear_finished(&state.db)
}
