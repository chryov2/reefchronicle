use tauri::State;

use crate::db::dives;
use crate::db::models::{Dive, DivePatch, FieldProvenance};
use crate::db::provenance::{self, NewEvent};
use crate::error::AppResult;
use crate::state::AppState;

#[tauri::command]
pub async fn list_dives(state: State<'_, AppState>) -> AppResult<Vec<Dive>> {
    dives::list(&state.db)
}

#[tauri::command]
pub async fn get_dive(state: State<'_, AppState>, id: String) -> AppResult<Dive> {
    dives::get(&state.db, &id)
}

#[tauri::command]
pub async fn create_dive(state: State<'_, AppState>, patch: Option<DivePatch>) -> AppResult<Dive> {
    let dive = dives::create(&state.db, patch.unwrap_or_default())?;
    provenance::record(&state.db, NewEvent::user("DIVE", &dive.id, "CREATED"))?;
    Ok(dive)
}

#[tauri::command]
pub async fn update_dive(
    state: State<'_, AppState>,
    id: String,
    patch: DivePatch,
) -> AppResult<Dive> {
    let dive = dives::update(&state.db, &id, patch)?;
    provenance::record(&state.db, NewEvent::user("DIVE", &id, "EDITED"))?;
    Ok(dive)
}

#[tauri::command]
pub async fn delete_dive(state: State<'_, AppState>, id: String) -> AppResult<()> {
    dives::delete(&state.db, &id)?;
    provenance::record(&state.db, NewEvent::user("DIVE", &id, "DELETED"))?;
    Ok(())
}

#[tauri::command]
pub async fn dive_provenance(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<Vec<FieldProvenance>> {
    dives::provenance(&state.db, &id)
}
