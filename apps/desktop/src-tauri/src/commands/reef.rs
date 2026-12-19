use serde_json::{Map, Value, json};
use tauri::State;

use crate::db::provenance::{self, NewEvent};
use crate::db::reef::{
    self as repo, Contribution, DiveSite, MatchProposal, Observation, Plot, Project, ReefEntity,
    Survey,
};
use crate::error::{AppError, AppResult};
use crate::jobs::reef_jobs;
use crate::reef::{self, DecisionRequest, EntityHistory, NewObservationRequest};
use crate::state::AppState;

fn fields(v: Value) -> AppResult<Map<String, Value>> {
    v.as_object()
        .cloned()
        .ok_or_else(|| AppError::Invalid("expected an object".into()))
}

// ── Projects ─────────────────────────────────────────────────────────────────
#[tauri::command]
pub async fn list_projects(state: State<'_, AppState>) -> AppResult<Vec<Project>> {
    repo::list_projects(&state.db)
}
#[tauri::command]
pub async fn get_project(state: State<'_, AppState>, id: String) -> AppResult<Project> {
    repo::get_project(&state.db, &id)
}
#[tauri::command]
pub async fn create_project(state: State<'_, AppState>, project: Value) -> AppResult<Project> {
    let p = repo::create_project(&state.db, project)?;
    provenance::record(&state.db, NewEvent::user("PROJECT", &p.id, "CREATED"))?;
    Ok(p)
}
#[tauri::command]
pub async fn update_project(
    state: State<'_, AppState>,
    id: String,
    patch: Value,
) -> AppResult<Project> {
    let p = repo::update_project(&state.db, &id, patch)?;
    provenance::record(&state.db, NewEvent::user("PROJECT", &id, "EDITED"))?;
    Ok(p)
}
#[tauri::command]
pub async fn delete_project(state: State<'_, AppState>, id: String) -> AppResult<()> {
    repo::delete_project(&state.db, &id)?;
    provenance::record(&state.db, NewEvent::user("PROJECT", &id, "DELETED"))?;
    Ok(())
}
#[tauri::command]
pub async fn project_impact(state: State<'_, AppState>, id: String) -> AppResult<Value> {
    repo::project_impact(&state.db, &id)
}

// ── Sites ────────────────────────────────────────────────────────────────────
#[tauri::command]
pub async fn list_sites(state: State<'_, AppState>) -> AppResult<Vec<DiveSite>> {
    repo::list_sites(&state.db)
}
#[tauri::command]
pub async fn create_site(state: State<'_, AppState>, site: Value) -> AppResult<DiveSite> {
    let s = repo::create_site(&state.db, site)?;
    provenance::record(&state.db, NewEvent::user("DIVE_SITE", &s.id, "CREATED"))?;
    Ok(s)
}
#[tauri::command]
pub async fn update_site(
    state: State<'_, AppState>,
    id: String,
    patch: Value,
) -> AppResult<DiveSite> {
    let s = repo::update_site(&state.db, &id, patch)?;
    provenance::record(&state.db, NewEvent::user("DIVE_SITE", &id, "EDITED"))?;
    Ok(s)
}
#[tauri::command]
pub async fn delete_site(state: State<'_, AppState>, id: String) -> AppResult<()> {
    repo::delete_site(&state.db, &id)
}

// ── Plots and surveys ────────────────────────────────────────────────────────
#[tauri::command]
pub async fn list_plots(
    state: State<'_, AppState>,
    project_id: Option<String>,
    site_id: Option<String>,
) -> AppResult<Vec<Plot>> {
    match (project_id, site_id) {
        (Some(p), _) => repo::plots_for_project(&state.db, &p),
        (None, Some(s)) => repo::plots_for_site(&state.db, &s),
        (None, None) => repo::list_all_plots(&state.db),
    }
}
#[tauri::command]
pub async fn create_plot(
    state: State<'_, AppState>,
    project_id: String,
    plot: Value,
) -> AppResult<Plot> {
    let p = repo::create_plot(&state.db, &project_id, fields(plot)?)?;
    provenance::record(
        &state.db,
        NewEvent::user("MONITORING_PLOT", &p.id, "CREATED"),
    )?;
    Ok(p)
}
#[tauri::command]
pub async fn update_plot(state: State<'_, AppState>, id: String, patch: Value) -> AppResult<Plot> {
    repo::update_plot(&state.db, &id, patch)
}
#[tauri::command]
pub async fn delete_plot(state: State<'_, AppState>, id: String) -> AppResult<()> {
    repo::delete_plot(&state.db, &id)
}
#[tauri::command]
pub async fn list_surveys(
    state: State<'_, AppState>,
    project_id: Option<String>,
    dive_id: Option<String>,
) -> AppResult<Vec<Survey>> {
    match (project_id, dive_id) {
        (Some(p), _) => repo::surveys_for_project(&state.db, &p),
        (None, Some(d)) => repo::surveys_for_dive(&state.db, &d),
        (None, None) => repo::list_all_surveys(&state.db),
    }
}
#[tauri::command]
pub async fn create_survey(state: State<'_, AppState>, survey: Value) -> AppResult<Survey> {
    let s = repo::create_survey(&state.db, survey)?;
    provenance::record(&state.db, NewEvent::user("SURVEY", &s.id, "CREATED"))?;
    Ok(s)
}
#[tauri::command]
pub async fn update_survey(
    state: State<'_, AppState>,
    id: String,
    patch: Value,
) -> AppResult<Survey> {
    repo::update_survey(&state.db, &id, patch)
}

// ── Entities ─────────────────────────────────────────────────────────────────
#[tauri::command]
pub async fn list_reef_entities(
    state: State<'_, AppState>,
    project_id: Option<String>,
    plot_id: Option<String>,
) -> AppResult<Vec<ReefEntity>> {
    repo::list_entities(&state.db, project_id.as_deref(), plot_id.as_deref())
}
#[tauri::command]
pub async fn get_reef_entity(state: State<'_, AppState>, id: String) -> AppResult<ReefEntity> {
    repo::get_entity(&state.db, &id)
}
#[tauri::command]
pub async fn create_reef_entity(
    state: State<'_, AppState>,
    project_id: String,
    entity: Value,
) -> AppResult<ReefEntity> {
    let e = repo::create_entity(&state.db, &project_id, fields(entity)?)?;
    provenance::record(
        &state.db,
        NewEvent::user("REEF_ENTITY", &e.id, "CREATED").details(json!({ "code": e.code })),
    )?;
    Ok(e)
}
#[tauri::command]
pub async fn update_reef_entity(
    state: State<'_, AppState>,
    id: String,
    patch: Value,
) -> AppResult<ReefEntity> {
    let e = repo::update_entity(&state.db, &id, patch)?;
    provenance::record(&state.db, NewEvent::user("REEF_ENTITY", &id, "EDITED"))?;
    Ok(e)
}
#[tauri::command]
pub async fn reef_entity_history(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<EntityHistory> {
    reef::entity_history(&state.db, &id)
}

// ── Observations and matching ────────────────────────────────────────────────
#[tauri::command]
pub async fn observe_encounter(
    state: State<'_, AppState>,
    request: NewObservationRequest,
) -> AppResult<Observation> {
    reef::observe_encounter(&state.db, &request)
}
#[tauri::command]
pub async fn observation_for_encounter(
    state: State<'_, AppState>,
    encounter_id: String,
) -> AppResult<Option<Observation>> {
    repo::observation_for_encounter(&state.db, &encounter_id)
}
#[tauri::command]
pub async fn update_observation(
    state: State<'_, AppState>,
    id: String,
    patch: Value,
) -> AppResult<Observation> {
    let o = repo::update_observation(&state.db, &id, patch)?;
    provenance::record(&state.db, NewEvent::user("OBSERVATION", &id, "EDITED"))?;
    Ok(o)
}
#[tauri::command]
pub async fn delete_observation(state: State<'_, AppState>, id: String) -> AppResult<()> {
    repo::delete_observation(&state.db, &id)
}
#[tauri::command]
pub async fn list_observations(
    state: State<'_, AppState>,
    entity_id: Option<String>,
    plot_id: Option<String>,
    dive_id: Option<String>,
) -> AppResult<Vec<Observation>> {
    if let Some(e) = entity_id {
        return repo::observations_for_entity(&state.db, &e);
    }
    if let Some(p) = plot_id {
        return repo::observations_for_plot(&state.db, &p);
    }
    if let Some(d) = dive_id {
        return repo::observations_for_dive(&state.db, &d);
    }
    repo::unmatched_observations(&state.db)
}
/// Queues candidate matching for an observation (all three methods).
#[tauri::command]
pub async fn find_matches(state: State<'_, AppState>, observation_id: String) -> AppResult<String> {
    repo::get_observation(&state.db, &observation_id)?;
    if state
        .jobs
        .has_active_for("OBSERVATION", &observation_id, reef_jobs::KIND)
    {
        return Err(AppError::Conflict(
            "matching is already running for this observation".into(),
        ));
    }
    let job = state.jobs.enqueue(
        reef_jobs::KIND,
        Some("OBSERVATION"),
        Some(&observation_id),
        json!({ "observation_id": observation_id }),
    )?;
    Ok(job.id)
}
#[tauri::command]
pub async fn match_proposals(
    state: State<'_, AppState>,
    observation_id: String,
) -> AppResult<Vec<MatchProposal>> {
    repo::proposals_for_observation(&state.db, &observation_id)
}
#[tauri::command]
pub async fn unverified_match_proposals(
    state: State<'_, AppState>,
) -> AppResult<Vec<MatchProposal>> {
    repo::unverified_proposals(&state.db)
}
#[tauri::command]
pub async fn decide_match(
    state: State<'_, AppState>,
    request: DecisionRequest,
) -> AppResult<Observation> {
    reef::decide(&state.db, &request)
}

// ── Contributions ────────────────────────────────────────────────────────────
#[tauri::command]
pub async fn offer_contributions(
    state: State<'_, AppState>,
    dive_id: String,
) -> AppResult<Vec<Contribution>> {
    reef::offer_contributions(&state.db, &dive_id)?;
    repo::contributions_for_dive(&state.db, &dive_id)
}
#[tauri::command]
pub async fn list_contributions(
    state: State<'_, AppState>,
    dive_id: Option<String>,
) -> AppResult<Vec<Contribution>> {
    match dive_id {
        Some(d) => repo::contributions_for_dive(&state.db, &d),
        None => repo::list_contributions(&state.db),
    }
}
#[tauri::command]
pub async fn respond_to_contribution(
    state: State<'_, AppState>,
    id: String,
    accept: bool,
    note: Option<String>,
) -> AppResult<Contribution> {
    reef::respond_to_offer(&state.db, &id, accept, note.as_deref())
}
