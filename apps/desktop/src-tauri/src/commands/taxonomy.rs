use tauri::State;

use crate::db::taxa::{self as repo, BucketItem, Taxon};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::taxonomy::{self, TaxonProfile};

/// Resolves a display name (e.g. "Acropora sp.") or AphiaID to a cached/online taxon.
#[tauri::command]
pub async fn resolve_taxon(
    state: State<'_, AppState>,
    name: String,
    aphia_id: Option<i64>,
    online: Option<bool>,
) -> AppResult<Option<Taxon>> {
    taxonomy::resolve(&state.db, &name, aphia_id, online.unwrap_or(true)).await
}

#[tauri::command]
pub async fn taxon_profile(
    state: State<'_, AppState>,
    taxon_id: String,
    online: Option<bool>,
) -> AppResult<TaxonProfile> {
    taxonomy::profile(&state.db, &taxon_id, online.unwrap_or(true)).await
}

/// Resolve + profile in one call for the inspector's biology panel.
#[tauri::command]
pub async fn biology_for_name(
    state: State<'_, AppState>,
    name: String,
    aphia_id: Option<i64>,
    online: Option<bool>,
) -> AppResult<Option<TaxonProfile>> {
    let online = online.unwrap_or(true);
    match taxonomy::resolve(&state.db, &name, aphia_id, online).await? {
        Some(t) => Ok(Some(taxonomy::profile(&state.db, &t.id, online).await?)),
        None => Ok(None),
    }
}

#[tauri::command]
pub async fn search_taxa(state: State<'_, AppState>, query: String) -> AppResult<Vec<Taxon>> {
    if query.trim().len() < 2 {
        return Ok(vec![]);
    }
    repo::search_local(&state.db, &query, 25)
}

#[tauri::command]
pub async fn list_taxa(state: State<'_, AppState>) -> AppResult<Vec<Taxon>> {
    repo::all(&state.db)
}

// ── Bucket list ──────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn bucket_list(state: State<'_, AppState>) -> AppResult<Vec<BucketItem>> {
    repo::bucket_list(&state.db)
}

#[tauri::command]
pub async fn bucket_add(
    state: State<'_, AppState>,
    label: String,
    taxon_id: Option<String>,
) -> AppResult<BucketItem> {
    if label.trim().is_empty() {
        return Err(AppError::Invalid("a name is required".into()));
    }
    repo::bucket_add(&state.db, &label, taxon_id.as_deref())
}

#[tauri::command]
pub async fn bucket_achieve(
    state: State<'_, AppState>,
    id: String,
    encounter_id: Option<String>,
) -> AppResult<Vec<BucketItem>> {
    repo::bucket_achieve(&state.db, &id, encounter_id.as_deref())?;
    repo::bucket_list(&state.db)
}

#[tauri::command]
pub async fn bucket_remove(state: State<'_, AppState>, id: String) -> AppResult<Vec<BucketItem>> {
    repo::bucket_remove(&state.db, &id)?;
    repo::bucket_list(&state.db)
}
