use serde_json::{Value, json};
use tauri::State;
use tauri_plugin_opener::OpenerExt;

use crate::db::settings;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::sync::{self, ApiClient, Conflict, SyncReport, SyncStatus, auth};

async fn client(state: &AppState) -> AppResult<ApiClient> {
    let cfg = sync::config(&state.db)?;
    let mut tokens = auth::load(&state.paths.root)
        .ok_or_else(|| AppError::Invalid("sign in to the ReefChronicle server first".into()))?;
    if tokens.is_expired(60) {
        tokens = auth::refresh(&tokens).await?;
        auth::save(&state.paths.root, &tokens)?;
    }
    ApiClient::new(&cfg.api_url, &tokens.access_token)
}

#[tauri::command]
pub async fn sync_status(state: State<'_, AppState>) -> AppResult<SyncStatus> {
    sync::status(&state.db, &state.paths)
}

#[tauri::command]
pub async fn sync_set_config(
    state: State<'_, AppState>,
    api_url: Option<String>,
    issuer: Option<String>,
) -> AppResult<SyncStatus> {
    if let Some(u) = api_url.filter(|s| !s.trim().is_empty()) {
        settings::set(&state.db, "sync.api_url", &json!(u.trim()))?;
    }
    if let Some(i) = issuer.filter(|s| !s.trim().is_empty()) {
        settings::set(&state.db, "sync.issuer", &json!(i.trim()))?;
    }
    sync::status(&state.db, &state.paths)
}

/// Opens the system browser for OIDC sign-in and waits for the loopback redirect.
#[tauri::command]
pub async fn sync_login(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    login_hint: Option<String>,
) -> AppResult<SyncStatus> {
    let cfg = sync::config(&state.db)?;
    let pending = auth::start_login(&cfg.issuer, &cfg.client_id, login_hint.as_deref()).await?;
    app.opener()
        .open_url(pending.authorize_url.clone(), None::<&str>)
        .map_err(|e| AppError::internal(format!("cannot open browser: {e}")))?;
    let mut tokens = pending.finish().await?;
    let me = ApiClient::new(&cfg.api_url, &tokens.access_token)?
        .get("/me")
        .await
        .ok();
    tokens.user = me;
    auth::save(&state.paths.root, &tokens)?;
    sync::status(&state.db, &state.paths)
}

#[tauri::command]
pub async fn sync_logout(state: State<'_, AppState>) -> AppResult<SyncStatus> {
    auth::clear(&state.paths.root)?;
    sync::status(&state.db, &state.paths)
}

#[tauri::command]
pub async fn sync_select_dive(
    state: State<'_, AppState>,
    dive_id: String,
    selected: bool,
) -> AppResult<Vec<String>> {
    sync::select_dive(&state.db, &dive_id, selected)?;
    sync::selected_dives(&state.db)
}

#[tauri::command]
pub async fn sync_now(state: State<'_, AppState>) -> AppResult<SyncReport> {
    let api = client(&state).await?;
    sync::run(&state.db, &api).await
}

#[tauri::command]
pub async fn sync_conflicts(state: State<'_, AppState>) -> AppResult<Vec<Conflict>> {
    sync::conflicts(&state.db)
}

#[tauri::command]
pub async fn sync_resolve_conflict(
    state: State<'_, AppState>,
    conflict_id: String,
    resolution: String,
) -> AppResult<Vec<Conflict>> {
    sync::resolve_conflict(&state.db, &conflict_id, &resolution)?;
    sync::conflicts(&state.db)
}

#[tauri::command]
pub async fn sync_retry_failed(state: State<'_, AppState>) -> AppResult<usize> {
    sync::retry_failed(&state.db)
}

/// Preview of what would be sent (never includes file paths or original video).
#[tauri::command]
pub async fn sync_preview(state: State<'_, AppState>) -> AppResult<Value> {
    let (payloads, skipped) = sync::collect_payloads(&state.db)?;
    let mut counts = serde_json::Map::new();
    for (ty, _, _) in &payloads {
        let n = counts.get(ty).and_then(Value::as_u64).unwrap_or(0) + 1;
        counts.insert(ty.clone(), json!(n));
    }
    Ok(json!({ "counts": counts, "skipped": skipped }))
}

/// Reef entities shared by other members of the user's projects (from the pull feed;
/// read-only, never copied into local reef records).
#[tauri::command]
pub async fn sync_shared_reef_entities(
    state: State<'_, AppState>,
) -> AppResult<Vec<sync::merge::SharedReefEntity>> {
    sync::merge::shared_reef_entities(&state.db)
}

/// The organization a shared dive is shared with, if any.
#[tauri::command]
pub async fn sync_dive_org(
    state: State<'_, AppState>,
    dive_id: String,
) -> AppResult<Option<String>> {
    sync::dive_share_org(&state.db, &dive_id)
}

#[tauri::command]
pub async fn sync_set_dive_org(
    state: State<'_, AppState>,
    dive_id: String,
    org_id: Option<String>,
) -> AppResult<Option<String>> {
    sync::set_dive_share_org(&state.db, &dive_id, org_id.as_deref())?;
    sync::dive_share_org(&state.db, &dive_id)
}

/// The signed-in user's organization memberships (from the server's `/me`).
#[tauri::command]
pub async fn sync_memberships(state: State<'_, AppState>) -> AppResult<Value> {
    let api = client(&state).await?;
    let me = api.get("/me").await?;
    Ok(me.get("memberships").cloned().unwrap_or_else(|| json!([])))
}
