//! Reef-monitoring services: observations from encounters, candidate gathering and match
//! scoring persistence, append-style match decisions, entity history and citizen-science
//! contribution offers. Scores are ranked suggestions with component breakdowns; nothing is
//! merged automatically and "not seen in this video" is coverage, never a condition claim.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::db::analysis as analysis_repo;
use crate::db::provenance::{self, NewEvent};
use crate::db::reef::{self as repo, Contribution, MatchProposal, Observation, Plot, ReefEntity};
use crate::db::{Db, dives, media, telemetry as telemetry_repo};
use crate::error::{AppError, AppResult};

pub const METHODS: &[&str] = &["APPEARANCE_ONLY", "LOCATION_ONLY", "COMBINED"];
pub const OFFER_RADIUS_M: f64 = 2000.0;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewObservationRequest {
    pub encounter_id: String,
    pub project_id: String,
    pub plot_id: Option<String>,
    pub survey_id: Option<String>,
    /// Manual depth; when absent the aligned telemetry at the encounter start is used.
    pub depth_m: Option<f64>,
    pub condition: Option<Value>,
    pub coverage_note: Option<String>,
    pub notes: Option<String>,
    pub landmarks: Option<Vec<String>>,
}

fn taxon_ranks_of(encounter: &analysis_repo::Encounter) -> Option<Value> {
    let ident = encounter.identification.as_ref()?;
    let mut m = Map::new();
    if let Some(obj) = ident.ranks.as_object() {
        for (rank, claim) in obj {
            if let Some(name) = claim.get("name").and_then(Value::as_str) {
                m.insert(rank.clone(), json!(name));
            }
        }
    }
    if m.is_empty() {
        None
    } else {
        Some(Value::Object(m))
    }
}

/// Depth at `time_s` from any telemetry stream aligned with the media, if available.
fn depth_from_telemetry(db: &Db, media_asset_id: &str, time_s: f64) -> AppResult<Option<f64>> {
    for a in telemetry_repo::alignments_for_media(db, media_asset_id)? {
        let rec = telemetry_repo::get(db, &a.telemetry_stream_id)?;
        if !rec.has_depth {
            continue;
        }
        let stream = crate::telemetry::load_stream(&rec)?;
        if let Some(s) = stream.sample_at(time_s + a.offset_s)
            && let Some(d) = s.depth_m
        {
            return Ok(Some(d));
        }
    }
    Ok(None)
}

/// Creates (or re-targets) the observation describing a reef-feature encounter.
pub fn observe_encounter(db: &Db, req: &NewObservationRequest) -> AppResult<Observation> {
    let enc = analysis_repo::get_encounter(db, &req.encounter_id)?;
    // Only stable reef features become persistent entities. Animals seen on different dives
    // are never assumed to be the same individual.
    if enc.kind != "REEF_FEATURE" {
        return Err(AppError::Invalid(
            "only reef features (coral, structures, landmarks) can be reef observations; mark this encounter as a reef feature first if the detector mislabelled it".into(),
        ));
    }
    let project = repo::get_project(db, &req.project_id)?;
    if let Some(p) = &req.plot_id {
        let plot = repo::get_plot(db, p)?;
        if plot.project_id != project.id {
            return Err(AppError::Invalid(
                "plot does not belong to the project".into(),
            ));
        }
    }
    let asset = media::get(db, &enc.media_asset_id)?;
    let track = analysis_repo::tracks_for_media(db, &enc.media_asset_id)?
        .into_iter()
        .find(|t| {
            Some(&t.id) == enc.primary_track_id.as_ref()
                || t.encounter_id.as_deref() == Some(&enc.id)
        });
    let (depth, depth_source) = match req.depth_m {
        Some(d) => (Some(d), Some("MANUAL".to_string())),
        None => match depth_from_telemetry(db, &enc.media_asset_id, enc.start_s)? {
            Some(d) => (Some(d), Some("TELEMETRY".to_string())),
            None => (None, None),
        },
    };
    let observed_at = asset.recorded_at.as_deref().and_then(|r| {
        chrono::DateTime::parse_from_rfc3339(r).ok().map(|t| {
            (t.with_timezone(&chrono::Utc)
                + chrono::Duration::milliseconds((enc.start_s * 1000.0) as i64))
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
        })
    });
    let dive_id = enc.dive_id.clone();
    let fields = json!({
        "survey_id": req.survey_id,
        "project_id": project.id,
        "plot_id": req.plot_id,
        "dive_id": dive_id,
        "media_asset_id": enc.media_asset_id,
        "encounter_id": enc.id,
        "video_track_id": track.as_ref().map(|t| t.id.clone()),
        "observed_at": observed_at,
        "time_s": enc.start_s,
        "depth_m": depth,
        "depth_source": depth_source,
        "taxon_name": enc.identification.as_ref().map(|i| i.display_name.clone()),
        "taxon_ranks": taxon_ranks_of(&enc),
        "condition": req.condition.clone().unwrap_or(json!({})),
        "coverage_note": req.coverage_note,
        "notes": req.notes,
        "landmarks": req.landmarks.clone().unwrap_or_default(),
        "thumbnail_path": enc.thumbnail_path,
        "embedding_path": track.as_ref().and_then(|t| t.embedding_path.clone()),
        "shape_descriptor": track.as_ref().and_then(|t| t.shape_descriptor.as_ref().map(|s| s.to_string())),
        "verification_state": enc.verification_state,
    });
    let obs = match repo::observation_for_encounter(db, &enc.id)? {
        Some(existing) => repo::update_observation(db, &existing.id, fields)?,
        None => repo::create_observation(db, fields)?,
    };
    provenance::record(
        db,
        NewEvent::user("OBSERVATION", &obs.id, "CREATED").details(json!({
            "encounter_id": enc.id, "project_id": project.id, "plot_id": req.plot_id, "depth_source": obs.depth_source
        })),
    )?;
    Ok(obs)
}

// ── Candidate gathering and match scoring ────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct Candidate {
    pub entity_id: String,
    pub code: String,
    pub embedding_paths: Vec<String>,
    pub shape: Option<Value>,
    pub taxon: Option<Value>,
    pub plot_id: Option<String>,
    pub depth_m: Option<f64>,
    pub landmarks: Vec<String>,
    /// SAME_PLOT | SAME_SITE | SAME_PROJECT (closest context first)
    pub context: String,
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Candidate entities for an observation: same plot first, then same site, then the project.
/// Observations' reference embeddings and shapes travel with each candidate.
pub fn gather_candidates(db: &Db, obs: &Observation) -> AppResult<Vec<Candidate>> {
    let project_id = obs
        .project_id
        .clone()
        .ok_or_else(|| AppError::Invalid("observation has no project".into()))?;
    let plots = repo::plots_for_project(db, &project_id)?;
    let my_plot: Option<&Plot> = obs
        .plot_id
        .as_ref()
        .and_then(|p| plots.iter().find(|x| &x.id == p));
    let my_site = my_plot.and_then(|p| p.site_id.clone());
    let mut out = Vec::new();
    for e in repo::list_entities(db, Some(&project_id), None)? {
        if e.status != "ACTIVE" {
            continue;
        }
        let context = if obs.plot_id.is_some() && e.plot_id == obs.plot_id {
            "SAME_PLOT"
        } else if my_site.is_some()
            && e.plot_id
                .as_ref()
                .and_then(|p| plots.iter().find(|x| &x.id == p))
                .and_then(|p| p.site_id.clone())
                == my_site
        {
            "SAME_SITE"
        } else {
            "SAME_PROJECT"
        };
        let refs = repo::observations_for_entity(db, &e.id)?;
        let refs: Vec<&Observation> = refs.iter().filter(|o| o.id != obs.id).collect();
        let embedding_paths: Vec<String> = refs
            .iter()
            .filter_map(|o| o.embedding_path.clone())
            .collect();
        let shape = refs.iter().rev().find_map(|o| {
            o.shape_descriptor
                .as_ref()
                .and_then(|s| serde_json::from_str(s).ok())
        });
        let depth = e
            .depth_m
            .or_else(|| refs.iter().rev().find_map(|o| o.depth_m));
        let mut landmarks = strings(&e.landmarks);
        for o in &refs {
            for l in strings(&o.landmarks) {
                if !landmarks.contains(&l) {
                    landmarks.push(l);
                }
            }
        }
        out.push(Candidate {
            entity_id: e.id.clone(),
            code: e.code.clone(),
            embedding_paths,
            shape,
            taxon: e
                .taxon_ranks
                .clone()
                .or_else(|| refs.iter().rev().find_map(|o| o.taxon_ranks.clone())),
            plot_id: e.plot_id.clone(),
            depth_m: depth,
            landmarks,
            context: context.into(),
        });
    }
    let order = |c: &Candidate| match c.context.as_str() {
        "SAME_PLOT" => 0,
        "SAME_SITE" => 1,
        _ => 2,
    };
    out.sort_by_key(order);
    Ok(out)
}

/// Worker `match_candidates` params for an observation and method.
pub fn match_params(obs: &Observation, candidates: &[Candidate], method: &str) -> Value {
    json!({
        "query": {
            "embedding_path": obs.embedding_path,
            "shape": obs.shape_descriptor.as_ref().and_then(|s| serde_json::from_str::<Value>(s).ok()),
            "taxon": obs.taxon_ranks,
            "plot_id": obs.plot_id,
            "depth_m": obs.depth_m,
            "landmarks": strings(&obs.landmarks),
        },
        "candidates": candidates,
        "method": method,
    })
}

/// Persists one method's ranked result (`matches.json` content) as proposals.
pub fn store_match_results(
    db: &Db,
    observation_id: &str,
    job_id: &str,
    matches: &Value,
) -> AppResult<Vec<MatchProposal>> {
    let method = matches
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("COMBINED")
        .to_string();
    let mock = matches
        .get("mock")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let provenance = matches.get("provenance").cloned();
    let mut ranked: Vec<&Value> = matches
        .get("candidates")
        .and_then(Value::as_array)
        .map(|a| a.iter().collect())
        .unwrap_or_default();
    ranked.sort_by(|a, b| {
        let sa = a.get("overall_score").and_then(Value::as_i64).unwrap_or(0);
        let sb = b.get("overall_score").and_then(Value::as_i64).unwrap_or(0);
        sb.cmp(&sa)
    });
    for (i, c) in ranked.iter().enumerate() {
        let Some(entity_id) = c.get("entity_id").and_then(Value::as_str) else {
            continue;
        };
        repo::insert_proposal(
            db,
            json!({
                "observation_id": observation_id,
                "candidate_entity_id": entity_id,
                "rank": c.get("rank").and_then(Value::as_i64).unwrap_or(i as i64 + 1),
                "overall_score": c.get("overall_score").and_then(Value::as_i64).unwrap_or(0),
                "components": c.get("components").cloned().unwrap_or(json!({})),
                "method": method,
                "status": "UNVERIFIED",
                "provenance": provenance,
                "mock": mock,
                "job_id": job_id,
            }),
        )?;
    }
    if method == "COMBINED" && !ranked.is_empty() {
        repo::update_observation(db, observation_id, json!({ "match_status": "PROPOSED" }))?;
    }
    provenance::record(
        db,
        NewEvent {
            subject_type: "OBSERVATION".into(),
            subject_id: observation_id.into(),
            event_type: "AI_GENERATED".into(),
            actor_type: "MODEL".into(),
            model_family: provenance
                .as_ref()
                .and_then(|p| p.get("reidentifier"))
                .and_then(|r| r.get("family"))
                .and_then(Value::as_str)
                .map(str::to_string),
            details: Some(
                json!({ "method": method, "candidates": ranked.len(), "job_id": job_id, "mock": mock }),
            ),
            ..Default::default()
        },
    )?;
    repo::proposals_for_observation(db, observation_id)
}

// ── Decisions (append-style) ─────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchDecision {
    Confirm,
    Reject,
    CreateNew,
    LeaveUnverified,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DecisionRequest {
    pub observation_id: String,
    pub decision: MatchDecision,
    /// For confirm: the chosen proposal (any rank, any method).
    pub proposal_id: Option<String>,
    /// For create_new: optional entity fields (kind, name, description).
    pub entity: Option<Value>,
    pub note: Option<String>,
    pub reviewer_role: Option<String>,
}

fn touch_entity_dates(db: &Db, entity_id: &str) -> AppResult<()> {
    let obs = repo::observations_for_entity(db, entity_id)?;
    let first = obs.iter().filter_map(|o| o.observed_at.clone()).min();
    let last = obs.iter().filter_map(|o| o.observed_at.clone()).max();
    let patch = json!({ "first_observed_at": first, "last_observed_at": last });
    repo::update_entity(db, entity_id, patch)?;
    Ok(())
}

pub fn decide(db: &Db, req: &DecisionRequest) -> AppResult<Observation> {
    let obs = repo::get_observation(db, &req.observation_id)?;
    let expert = matches!(
        req.reviewer_role.as_deref(),
        Some("EXPERT") | Some("REVIEWER")
    );
    let state = if expert {
        "EXPERT_VERIFIED"
    } else {
        "USER_CONFIRMED"
    };
    match req.decision {
        MatchDecision::Confirm => {
            let pid = req
                .proposal_id
                .clone()
                .ok_or_else(|| AppError::Invalid("proposal_id is required to confirm".into()))?;
            let proposal = repo::get_proposal(db, &pid)?;
            if proposal.observation_id != obs.id {
                return Err(AppError::Invalid(
                    "proposal belongs to another observation".into(),
                ));
            }
            // Every other open proposal for this observation is superseded (never deleted).
            for p in repo::proposals_for_observation(db, &obs.id)? {
                if p.id != pid && p.status == "UNVERIFIED" {
                    repo::set_proposal_status(db, &p.id, "SUPERSEDED", None)?;
                }
            }
            repo::set_proposal_status(db, &pid, "CONFIRMED", req.note.as_deref())?;
            repo::update_observation(
                db,
                &obs.id,
                json!({ "entity_id": proposal.candidate_entity_id, "match_status": "MATCHED", "verification_state": state }),
            )?;
            touch_entity_dates(db, &proposal.candidate_entity_id)?;
            analysis_repo::add_review(
                db,
                "OBSERVATION",
                &obs.id,
                Some(&obs.verification_state),
                state,
                req.note.as_deref(),
                req.reviewer_role.as_deref(),
            )?;
            provenance::record(
                db,
                NewEvent::user("OBSERVATION", &obs.id, "MATCH_DECIDED").details(json!({
                    "decision": "confirm", "proposal_id": pid, "entity_id": proposal.candidate_entity_id,
                    "overall_score": proposal.overall_score, "method": proposal.method, "note": req.note
                })),
            )?;
        }
        MatchDecision::Reject => {
            if let Some(pid) = &req.proposal_id {
                repo::set_proposal_status(db, pid, "REJECTED", req.note.as_deref())?;
            } else {
                for p in repo::proposals_for_observation(db, &obs.id)? {
                    if p.status == "UNVERIFIED" {
                        repo::set_proposal_status(db, &p.id, "REJECTED", req.note.as_deref())?;
                    }
                }
            }
            provenance::record(
                db,
                NewEvent::user("OBSERVATION", &obs.id, "MATCH_DECIDED")
                    .details(json!({ "decision": "reject", "proposal_id": req.proposal_id, "note": req.note })),
            )?;
        }
        MatchDecision::CreateNew => {
            let project_id = obs
                .project_id
                .clone()
                .ok_or_else(|| AppError::Invalid("observation has no project".into()))?;
            let mut fields: Map<String, Value> = req
                .entity
                .clone()
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default();
            fields.entry("kind").or_insert(json!("CORAL_COLONY"));
            fields.insert("plot_id".into(), json!(obs.plot_id));
            fields.insert("taxon_name".into(), json!(obs.taxon_name));
            fields.insert(
                "taxon_ranks".into(),
                obs.taxon_ranks.clone().unwrap_or(Value::Null),
            );
            fields.insert("depth_m".into(), json!(obs.depth_m));
            fields.insert("landmarks".into(), obs.landmarks.clone());
            fields.insert("first_observed_at".into(), json!(obs.observed_at));
            fields.insert("last_observed_at".into(), json!(obs.observed_at));
            fields.insert("reference_media_asset_id".into(), json!(obs.media_asset_id));
            let entity = repo::create_entity(db, &project_id, fields)?;
            repo::update_entity(
                db,
                &entity.id,
                json!({ "reference_observation_id": obs.id }),
            )?;
            for p in repo::proposals_for_observation(db, &obs.id)? {
                if p.status == "UNVERIFIED" {
                    repo::set_proposal_status(db, &p.id, "REJECTED", Some("new entity created"))?;
                }
            }
            repo::update_observation(
                db,
                &obs.id,
                json!({ "entity_id": entity.id, "match_status": "NEW_ENTITY", "verification_state": state }),
            )?;
            provenance::record(
                db,
                NewEvent::user("REEF_ENTITY", &entity.id, "CREATED")
                    .details(json!({ "from_observation": obs.id, "code": entity.code })),
            )?;
            provenance::record(
                db,
                NewEvent::user("OBSERVATION", &obs.id, "MATCH_DECIDED")
                    .details(json!({ "decision": "create_new", "entity_id": entity.id, "code": entity.code })),
            )?;
        }
        MatchDecision::LeaveUnverified => {
            provenance::record(
                db,
                NewEvent::user("OBSERVATION", &obs.id, "MATCH_DECIDED")
                    .details(json!({ "decision": "leave_unverified" })),
            )?;
        }
    }
    repo::get_observation(db, &obs.id)
}

// ── Entity history ───────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct EntityHistory {
    pub entity: ReefEntity,
    pub observations: Vec<Observation>,
    /// Confirmed proposal per observation (score that linked it), if any.
    pub links: Vec<MatchProposal>,
    pub reviews: Vec<analysis_repo::Review>,
    pub events: Vec<crate::db::models::ProvenanceEvent>,
}

pub fn entity_history(db: &Db, entity_id: &str) -> AppResult<EntityHistory> {
    let entity = repo::get_entity(db, entity_id)?;
    let observations = repo::observations_for_entity(db, entity_id)?;
    let mut links = Vec::new();
    let mut reviews = Vec::new();
    for o in &observations {
        links.extend(
            repo::proposals_for_observation(db, &o.id)?
                .into_iter()
                .filter(|p| p.status == "CONFIRMED"),
        );
        reviews.extend(analysis_repo::reviews_for(db, "OBSERVATION", &o.id)?);
    }
    Ok(EntityHistory {
        entity,
        observations,
        links,
        reviews,
        events: provenance::for_subject(db, "REEF_ENTITY", entity_id)?,
    })
}

// ── Contribution offers ──────────────────────────────────────────────────────

pub fn haversine_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let r = 6_371_000.0;
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let dp = (lat2 - lat1).to_radians();
    let dl = (lon2 - lon1).to_radians();
    let a = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * r * a.sqrt().atan2((1.0 - a).sqrt())
}

/// Finds projects whose plots/sites plausibly overlap a dive and records OFFERED contributions.
/// Consent is never implied: offers stay OFFERED until the diver accepts.
pub fn offer_contributions(db: &Db, dive_id: &str) -> AppResult<Vec<Contribution>> {
    let dive = dives::get(db, dive_id)?;
    let sites = repo::list_sites(db)?;
    let mut offers = Vec::new();
    for project in repo::list_projects(db)? {
        if !project.accepts_contributions || project.status != "ACTIVE" {
            continue;
        }
        let plots = repo::plots_for_project(db, &project.id)?;
        if plots.is_empty() {
            continue;
        }
        let mut best: Option<(f64, Option<String>, Option<String>, String)> = None;
        for plot in &plots {
            if dive.site_id.is_some() && plot.site_id == dive.site_id {
                best = Some((
                    0.0,
                    Some(plot.id.clone()),
                    plot.site_id.clone(),
                    "same dive site".into(),
                ));
                break;
            }
            let center = plot.latitude.zip(plot.longitude).or_else(|| {
                plot.site_id
                    .as_ref()
                    .and_then(|s| sites.iter().find(|x| &x.id == s))
                    .and_then(|s| s.latitude.zip(s.longitude))
            });
            if let (Some(lat), Some(lon), Some((clat, clon))) =
                (dive.surface_latitude, dive.surface_longitude, center)
            {
                let d = haversine_m(lat, lon, clat, clon);
                if d <= OFFER_RADIUS_M && best.as_ref().is_none_or(|b| d < b.0) {
                    best = Some((
                        d,
                        Some(plot.id.clone()),
                        plot.site_id.clone(),
                        format!("surface position within {:.0} m", d),
                    ));
                }
            }
        }
        if let Some((distance, plot_id, site_id, reason)) = best {
            let c = repo::upsert_offer(
                db,
                Map::from_iter([
                    ("dive_id".to_string(), json!(dive_id)),
                    ("project_id".to_string(), json!(project.id)),
                    ("plot_id".to_string(), json!(plot_id)),
                    ("site_id".to_string(), json!(site_id)),
                    ("status".to_string(), json!("OFFERED")),
                    ("reason".to_string(), json!(reason)),
                    ("distance_m".to_string(), json!(distance)),
                ]),
            )?;
            offers.push(c);
        }
    }
    Ok(offers)
}

pub fn respond_to_offer(
    db: &Db,
    contribution_id: &str,
    accept: bool,
    note: Option<&str>,
) -> AppResult<Contribution> {
    let c = repo::get_contribution(db, contribution_id)?;
    let ts = crate::db::now();
    let patch = if accept {
        let obs_ids: Vec<String> = repo::observations_for_dive(db, &c.dive_id)?
            .into_iter()
            .filter(|o| o.project_id.as_deref() == Some(&c.project_id))
            .map(|o| o.id)
            .collect();
        json!({ "status": "ACCEPTED", "consented_at": ts, "declined_at": Value::Null, "observation_ids": obs_ids, "review_note": note })
    } else {
        json!({ "status": "DECLINED", "declined_at": ts, "review_note": note })
    };
    let updated = repo::update_contribution(db, contribution_id, patch)?;
    provenance::record(
        db,
        NewEvent::user(
            "CONTRIBUTION",
            contribution_id,
            if accept { "CONSENT_GIVEN" } else { "DECLINED" },
        )
        .details(json!({ "dive_id": c.dive_id, "project_id": c.project_id, "note": note })),
    )?;
    Ok(updated)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::models::DivePatch;

    fn project_with_plot(db: &Db) -> (String, String, String) {
        let site = repo::create_site(
            db,
            json!({"name": "Crystal Bay", "latitude": -8.6705, "longitude": 115.2126}),
        )
        .unwrap();
        let p = repo::create_project(db, json!({"name": "Nusa Penida restoration"})).unwrap();
        let plot = repo::create_plot(
            db,
            &p.id,
            Map::from_iter([("site_id".to_string(), json!(site.id))]),
        )
        .unwrap();
        (p.id, plot.id, site.id)
    }

    fn observation(
        db: &Db,
        project_id: &str,
        plot_id: Option<&str>,
        entity_id: Option<&str>,
        embedding: Option<&str>,
    ) -> Observation {
        repo::create_observation(
            db,
            json!({
                "project_id": project_id, "plot_id": plot_id, "entity_id": entity_id,
                "embedding_path": embedding, "depth_m": 12.0, "observed_at": "2027-07-14T03:00:00.000Z",
                "taxon_ranks": {"genus": "Acropora"}, "landmarks": ["big rock"]
            }),
        )
        .unwrap()
    }

    #[test]
    fn candidates_are_ordered_plot_then_site_then_project() {
        let db = Db::open_in_memory().unwrap();
        let (project, plot, site) = project_with_plot(&db);
        let plot_same_site = repo::create_plot(
            &db,
            &project,
            Map::from_iter([("site_id".to_string(), json!(site))]),
        )
        .unwrap();
        let far_plot = repo::create_plot(&db, &project, Map::new()).unwrap();
        let e_project = repo::create_entity(
            &db,
            &project,
            Map::from_iter([("plot_id".to_string(), json!(far_plot.id))]),
        )
        .unwrap();
        let e_site = repo::create_entity(
            &db,
            &project,
            Map::from_iter([("plot_id".to_string(), json!(plot_same_site.id))]),
        )
        .unwrap();
        let e_plot = repo::create_entity(
            &db,
            &project,
            Map::from_iter([("plot_id".to_string(), json!(plot))]),
        )
        .unwrap();
        observation(
            &db,
            &project,
            Some(&plot),
            Some(&e_plot.id),
            Some("/emb/a.npy"),
        );
        let query = observation(&db, &project, Some(&plot), None, Some("/emb/q.npy"));
        let cands = gather_candidates(&db, &query).unwrap();
        let ids: Vec<&str> = cands.iter().map(|c| c.entity_id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                e_plot.id.as_str(),
                e_site.id.as_str(),
                e_project.id.as_str()
            ]
        );
        assert_eq!(cands[0].context, "SAME_PLOT");
        assert_eq!(cands[0].embedding_paths, vec!["/emb/a.npy"]);
        assert_eq!(cands[0].landmarks, vec!["big rock"]);
        let params = match_params(&query, &cands, "COMBINED");
        assert_eq!(params["query"]["embedding_path"], json!("/emb/q.npy"));
        assert_eq!(params["candidates"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn proposals_rank_supersede_and_decisions_append() {
        let db = Db::open_in_memory().unwrap();
        let (project, plot, _) = project_with_plot(&db);
        let e1 = repo::create_entity(&db, &project, Map::new()).unwrap();
        let e2 = repo::create_entity(&db, &project, Map::new()).unwrap();
        let obs = observation(&db, &project, Some(&plot), None, None);
        let fixture = json!({
            "method": "COMBINED", "mock": true, "provenance": {"reidentifier": {"family": "weighted-components"}},
            "candidates": [
                {"entity_id": e2.id, "rank": 2, "overall_score": 61, "components": {"visual": 0.6, "plot": 1.0}},
                {"entity_id": e1.id, "rank": 1, "overall_score": 82, "components": {"visual": 0.89, "shape": 0.76, "taxonomy": 0.95, "plot": 1.0, "depth": 0.84, "landmark": null}}
            ]
        });
        let proposals = store_match_results(&db, &obs.id, "job-1", &fixture).unwrap();
        assert_eq!(proposals.len(), 2);
        assert_eq!(proposals[0].rank, 1);
        assert_eq!(proposals[0].candidate_entity_id, e1.id);
        assert_eq!(proposals[0].overall_score, 82);
        assert_eq!(proposals[0].candidate_code.as_deref(), Some("COR-0001"));
        assert!(proposals.iter().all(|p| p.status == "UNVERIFIED" && p.mock));
        assert_eq!(
            repo::get_observation(&db, &obs.id).unwrap().match_status,
            "PROPOSED"
        );

        // A re-run supersedes the old generation but keeps it browsable.
        repo::supersede_proposals(&db, &obs.id, Some("job-2")).unwrap();
        let again = store_match_results(&db, &obs.id, "job-2", &fixture).unwrap();
        assert_eq!(again.iter().filter(|p| p.status == "SUPERSEDED").count(), 2);
        assert_eq!(again.iter().filter(|p| p.status == "UNVERIFIED").count(), 2);

        let chosen = again
            .iter()
            .find(|p| p.status == "UNVERIFIED" && p.rank == 1)
            .unwrap();
        let decided = decide(
            &db,
            &DecisionRequest {
                observation_id: obs.id.clone(),
                decision: MatchDecision::Confirm,
                proposal_id: Some(chosen.id.clone()),
                entity: None,
                note: Some("same branching pattern".into()),
                reviewer_role: None,
            },
        )
        .unwrap();
        assert_eq!(decided.entity_id.as_deref(), Some(e1.id.as_str()));
        assert_eq!(decided.match_status, "MATCHED");
        assert_eq!(decided.verification_state, "USER_CONFIRMED");
        let all = repo::proposals_for_observation(&db, &obs.id).unwrap();
        assert_eq!(all.iter().filter(|p| p.status == "CONFIRMED").count(), 1);
        assert_eq!(all.iter().filter(|p| p.status == "UNVERIFIED").count(), 0);
        assert_eq!(
            repo::get_entity(&db, &e1.id)
                .unwrap()
                .last_observed_at
                .as_deref(),
            Some("2027-07-14T03:00:00.000Z")
        );
        let history = entity_history(&db, &e1.id).unwrap();
        assert_eq!(history.observations.len(), 1);
        assert_eq!(history.links.len(), 1);
        assert_eq!(history.reviews.len(), 1);

        // Create-new allocates the next code and links the observation.
        let obs2 = observation(&db, &project, Some(&plot), None, None);
        let d2 = decide(
            &db,
            &DecisionRequest {
                observation_id: obs2.id.clone(),
                decision: MatchDecision::CreateNew,
                proposal_id: None,
                entity: Some(json!({"kind": "RESTORATION_COLONY", "name": "Frame 3 colony"})),
                note: None,
                reviewer_role: Some("EXPERT".into()),
            },
        )
        .unwrap();
        assert_eq!(d2.match_status, "NEW_ENTITY");
        assert_eq!(d2.verification_state, "EXPERT_VERIFIED");
        let created = repo::get_entity(&db, d2.entity_id.as_ref().unwrap()).unwrap();
        assert_eq!(created.code, "COR-0003");
        assert_eq!(created.kind, "RESTORATION_COLONY");
        assert_eq!(
            created.reference_observation_id.as_deref(),
            Some(obs2.id.as_str())
        );
    }

    #[test]
    fn contribution_offers_use_site_or_distance_and_need_consent() {
        let db = Db::open_in_memory().unwrap();
        let (project, _plot, site) = project_with_plot(&db);
        assert!((haversine_m(-8.6705, 115.2126, -8.6705, 115.2126) - 0.0).abs() < 1e-6);
        assert!((haversine_m(0.0, 0.0, 0.0, 0.01) - 1113.0).abs() < 5.0);

        let near = dives::create(
            &db,
            DivePatch {
                surface_latitude: Some(Some(-8.675)),
                surface_longitude: Some(Some(115.215)),
                ..Default::default()
            },
        )
        .unwrap();
        let far = dives::create(
            &db,
            DivePatch {
                surface_latitude: Some(Some(-8.9)),
                surface_longitude: Some(Some(115.5)),
                ..Default::default()
            },
        )
        .unwrap();
        let same_site = dives::create(
            &db,
            DivePatch {
                site_id: Some(Some(site.clone())),
                ..Default::default()
            },
        )
        .unwrap();
        let none = dives::create(&db, DivePatch::default()).unwrap();

        let offers = offer_contributions(&db, &near.id).unwrap();
        assert_eq!(offers.len(), 1);
        assert_eq!(offers[0].status, "OFFERED");
        assert!(offers[0].distance_m.unwrap() < OFFER_RADIUS_M);
        assert_eq!(offers[0].project_id, project);
        assert!(offer_contributions(&db, &far.id).unwrap().is_empty());
        assert_eq!(
            offer_contributions(&db, &same_site.id).unwrap()[0]
                .reason
                .as_deref(),
            Some("same dive site")
        );
        assert!(offer_contributions(&db, &none.id).unwrap().is_empty());
        // Re-offering is idempotent.
        assert_eq!(
            offer_contributions(&db, &near.id).unwrap()[0].id,
            offers[0].id
        );

        let accepted = respond_to_offer(&db, &offers[0].id, true, None).unwrap();
        assert_eq!(accepted.status, "ACCEPTED");
        assert!(accepted.consented_at.is_some());
        let declined = respond_to_offer(&db, &offers[0].id, false, Some("not this time")).unwrap();
        assert_eq!(declined.status, "DECLINED");
        assert_eq!(repo::list_contributions(&db).unwrap().len(), 2);
        let impact = repo::project_impact(&db, &project).unwrap();
        assert_eq!(impact["plots"], json!(1));
    }
}
