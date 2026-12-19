use tauri::State;

use crate::error::AppResult;
use crate::passport::{self, Passport};
use crate::state::AppState;

/// The diver's species collection. `only_added` limits it to explicitly added encounters.
#[tauri::command]
pub async fn passport(state: State<'_, AppState>, only_added: Option<bool>) -> AppResult<Passport> {
    passport::build(&state.db, only_added.unwrap_or(false))
}
