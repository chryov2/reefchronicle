//! Persists worker analysis artifacts into SQLite and handles identification review.
//! The worker writes `analysis.json` + per-track files; this module records encounters, tracks
//! and AI identifications (all `AI_UNVERIFIED`) and keeps a full, append-only history.

use std::collections::HashSet;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::db::analysis::{
    self as repo, Encounter, Identification, NewEncounter, NewIdentification, NewTrack,
};
use crate::db::provenance::{self, NewEvent};
use crate::db::{Db, media};
use crate::error::{AppError, AppResult};
use crate::rerun::{self, Trace};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportedAnalysis {
    pub run_id: String,
    pub encounters: Vec<Encounter>,
    pub detection_count: i64,
    pub mock: bool,
}

fn f64_of(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64)
}
fn str_of(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_string)
}

fn model_of(provenance: &Value, role: &str) -> (Option<String>, Option<String>) {
    let p = provenance.get(role);
    (
        p.and_then(|x| str_of(x, "family")),
        p.and_then(|x| str_of(x, "checkpoint").or_else(|| str_of(x, "version"))),
    )
}

/// The run's encounters to leave out, by index (see `rerun`). Each kept encounter that was found
/// again gets a provenance event naming the run and the encounter it stands for.
fn skipped_encounters(
    db: &Db,
    run: &repo::AnalysisRun,
    analysis: &Value,
    found: &[Value],
    mock: bool,
) -> AppResult<HashSet<usize>> {
    let traces: Vec<Trace> = found
        .iter()
        .map(|e| {
            let path = e.get("track").and_then(|t| str_of(t, "path"));
            Trace::load(
                &str_of(e, "category").unwrap_or_else(|| "object".into()),
                mock,
                e.get("seed"),
                path.as_deref().map(Path::new),
            )
        })
        .collect();
    let mut skipped: HashSet<usize> = (0..traces.len())
        .filter(|i| rerun::is_redundant(*i, &traces))
        .collect();
    let (family, version) = model_of(
        analysis.get("provenance").unwrap_or(&Value::Null),
        "detector",
    );
    for kept in repo::encounters_kept_by_rerun(db, &run.media_asset_id, &run.id)? {
        let track = kept
            .primary_track_id
            .as_deref()
            .and_then(|id| repo::get_track(db, id).ok());
        let trace = Trace::load(
            &kept.category,
            kept.mock,
            kept.seed_box.as_ref(),
            track.as_ref().map(|t| Path::new(&t.geometry_path)),
        );
        let Some((i, matched_by)) = rerun::find_same(&trace, &traces) else {
            continue;
        };
        skipped.insert(i);
        provenance::record(
            db,
            NewEvent {
                subject_type: "ENCOUNTER".into(),
                subject_id: kept.id.clone(),
                event_type: "FOUND_AGAIN".into(),
                actor_type: "MODEL".into(),
                model_family: family.clone(),
                model_version: version.clone(),
                source_media_asset_id: Some(run.media_asset_id.clone()),
                source_time_s: f64_of(&found[i], "start_s"),
                confidence: f64_of(&found[i], "mean_score"),
                details: Some(json!({
                    "run_id": run.id,
                    "matched_by": matched_by.as_str(),
                    "not_added": str_of(&found[i], "encounter_id"),
                    "ai_name": found[i].get("identification").and_then(|x| str_of(x, "display_name")),
                    "mock": mock,
                })),
                ..Default::default()
            },
        )?;
    }
    Ok(skipped)
}

/// Reads `analysis.json` written by the worker and records its encounters, tracks and
/// identifications for the given run, except those `rerun` finds are already there.
pub fn import_analysis(db: &Db, run_id: &str, analysis_path: &Path) -> AppResult<ImportedAnalysis> {
    let run = repo::get_run(db, run_id)?;
    let asset = media::get(db, &run.media_asset_id)?;
    let raw = std::fs::read(analysis_path).map_err(|e| {
        AppError::NotFound(format!(
            "analysis file missing ({}): {e}",
            analysis_path.display()
        ))
    })?;
    let analysis: Value = serde_json::from_slice(&raw)?;
    let mock = analysis
        .get("mock")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let provenance_all = analysis.get("provenance").cloned().unwrap_or(Value::Null);
    let detection_count = analysis
        .get("detection_count")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let (det_family, det_version) = model_of(&provenance_all, "detector");
    let (cls_family, cls_version) = model_of(&provenance_all, "classifier");

    let found = analysis
        .get("encounters")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let skipped = skipped_encounters(db, &run, &analysis, &found, mock)?;

    let mut encounters = Vec::new();
    for (i, enc) in found.into_iter().enumerate() {
        if skipped.contains(&i) {
            continue;
        }
        let encounter_id = str_of(&enc, "encounter_id");
        let category = str_of(&enc, "category").unwrap_or_else(|| "object".into());
        let kind = str_of(&enc, "kind").unwrap_or_else(|| "OTHER".into());
        let start_s = f64_of(&enc, "start_s").unwrap_or(0.0);
        let end_s = f64_of(&enc, "end_s").unwrap_or(start_s);
        let track = enc.get("track").filter(|t| !t.is_null());
        let thumbnail = track.and_then(|t| str_of(t, "thumbnail_path"));

        let saved = repo::insert_encounter(
            db,
            &NewEncounter {
                id: encounter_id.clone(),
                dive_id: asset.dive_id.clone(),
                media_asset_id: asset.id.clone(),
                analysis_run_id: Some(run.id.clone()),
                kind,
                category: category.clone(),
                start_s: track.and_then(|t| f64_of(t, "start_s")).unwrap_or(start_s),
                end_s: track.and_then(|t| f64_of(t, "end_s")).unwrap_or(end_s),
                confidence: f64_of(&enc, "mean_score"),
                primary_track_id: None,
                thumbnail_path: thumbnail.clone(),
                seed_box: enc.get("seed").cloned(),
                mock,
                condition_suggestion: enc.get("condition").filter(|c| !c.is_null()).cloned(),
            },
        )?;

        if let Some(t) = track
            && let Some(path) = str_of(t, "path")
        {
            // Frame count and first box come from the track file itself.
            let (frame_count, bbox_first, track_prov) = std::fs::read(&path)
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .map(|tj| {
                    let frames = tj.get("frames").and_then(Value::as_array);
                    (
                        frames.map(|f| f.len() as i64).unwrap_or(0),
                        frames
                            .and_then(|f| f.first())
                            .and_then(|f| f.get("bbox").cloned()),
                        tj.get("provenance").cloned(),
                    )
                })
                .unwrap_or((0, None, None));
            let track_row = repo::insert_track(
                db,
                &NewTrack {
                    id: str_of(t, "track_id"),
                    media_asset_id: asset.id.clone(),
                    analysis_run_id: Some(run.id.clone()),
                    encounter_id: Some(saved.id.clone()),
                    category,
                    start_s: f64_of(t, "start_s").unwrap_or(start_s),
                    end_s: f64_of(t, "end_s").unwrap_or(end_s),
                    frame_count,
                    confidence: f64_of(t, "confidence"),
                    tracking_quality: str_of(t, "quality"),
                    origin: "AUTO".into(),
                    geometry_path: path,
                    embedding_path: str_of(&enc, "embedding_path"),
                    shape_descriptor: enc.get("shape").filter(|s| !s.is_null()).cloned(),
                    thumbnail_path: thumbnail,
                    bbox_first,
                    provenance: track_prov.or_else(|| Some(provenance_all.clone())),
                    mock,
                },
            )?;
            db.lock().execute(
                "UPDATE encounters SET primary_track_id = ?1 WHERE id = ?2",
                rusqlite::params![track_row.id, saved.id],
            )?;
        }

        if let Some(ident) = enc.get("identification").filter(|i| !i.is_null()) {
            repo::add_identification(
                db,
                &NewIdentification {
                    subject_type: "ENCOUNTER".into(),
                    subject_id: saved.id.clone(),
                    taxon_id: None,
                    ranks: ident.get("ranks").cloned().unwrap_or(json!({})),
                    display_name: str_of(ident, "display_name")
                        .unwrap_or_else(|| "Unidentified".into()),
                    display_rank: str_of(ident, "display_rank"),
                    common_name: str_of(ident, "common_name"),
                    aphia_id: ident.get("aphia_id").and_then(Value::as_i64),
                    alternatives: ident.get("alternatives").cloned().unwrap_or(json!([])),
                    source: "AI".into(),
                    model_family: cls_family.clone(),
                    model_version: cls_version.clone(),
                    calibrated: ident
                        .get("calibrated")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    verification_state: "AI_UNVERIFIED".into(),
                    rationale: None,
                },
            )?;
        }

        provenance::record(
            db,
            NewEvent {
                subject_type: "ENCOUNTER".into(),
                subject_id: saved.id.clone(),
                event_type: "AI_GENERATED".into(),
                actor_type: "MODEL".into(),
                actor_id: None,
                model_family: det_family.clone(),
                model_version: det_version.clone(),
                parameters: analysis.get("settings").cloned(),
                source_media_asset_id: Some(asset.id.clone()),
                source_time_s: Some(start_s),
                source_frame_index: None,
                confidence: f64_of(&enc, "mean_score"),
                details: Some(
                    json!({ "run_id": run.id, "mock": mock, "provenance": provenance_all }),
                ),
            },
        )?;
        encounters.push(repo::get_encounter(db, &saved.id)?);
    }

    repo::retire_unverified_encounters(db, &asset.id, &run.id)?;
    Ok(ImportedAnalysis {
        run_id: run.id.clone(),
        encounters,
        detection_count,
        mock,
    })
}

/// Records a manually created track (click-to-track) as its own encounter.
pub fn import_manual_track(
    db: &Db,
    media_asset_id: &str,
    track_path: &Path,
    thumbnail_path: Option<&str>,
    category: &str,
    mock: bool,
) -> AppResult<Encounter> {
    let asset = media::get(db, media_asset_id)?;
    let raw = std::fs::read(track_path)?;
    let tj: Value = serde_json::from_slice(&raw)?;
    let frames = tj.get("frames").and_then(Value::as_array);
    let start_s = f64_of(&tj, "start_s").unwrap_or(0.0);
    let end_s = f64_of(&tj, "end_s").unwrap_or(start_s);
    let enc = repo::insert_encounter(
        db,
        &NewEncounter {
            id: None,
            dive_id: asset.dive_id.clone(),
            media_asset_id: asset.id.clone(),
            analysis_run_id: None,
            kind: "OTHER".into(),
            category: category.into(),
            start_s,
            end_s,
            confidence: f64_of(&tj, "confidence"),
            primary_track_id: None,
            thumbnail_path: thumbnail_path.map(str::to_string),
            seed_box: None,
            mock,
            condition_suggestion: None,
        },
    )?;
    let track = repo::insert_track(
        db,
        &NewTrack {
            id: str_of(&tj, "track_id"),
            media_asset_id: asset.id.clone(),
            analysis_run_id: None,
            encounter_id: Some(enc.id.clone()),
            category: category.into(),
            start_s,
            end_s,
            frame_count: frames.map(|f| f.len() as i64).unwrap_or(0),
            confidence: f64_of(&tj, "confidence"),
            tracking_quality: str_of(&tj, "tracking_quality"),
            origin: "MANUAL".into(),
            geometry_path: track_path.to_string_lossy().into(),
            embedding_path: None,
            shape_descriptor: None,
            thumbnail_path: thumbnail_path.map(str::to_string),
            bbox_first: frames
                .and_then(|f| f.first())
                .and_then(|f| f.get("bbox").cloned()),
            provenance: tj.get("provenance").cloned(),
            mock,
        },
    )?;
    db.lock().execute(
        "UPDATE encounters SET primary_track_id = ?1 WHERE id = ?2",
        rusqlite::params![track.id, enc.id],
    )?;
    provenance::record(
        db,
        NewEvent::user("ENCOUNTER", &enc.id, "CREATED")
            .details(json!({ "origin": "MANUAL", "track_id": track.id, "mock": mock })),
    )?;
    repo::get_encounter(db, &enc.id)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewAction {
    Confirm,
    Reject,
    Correct,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReviewRequest {
    pub encounter_id: String,
    pub action: ReviewAction,
    /// For `correct`: the identification the user asserts.
    pub display_name: Option<String>,
    pub display_rank: Option<String>,
    pub ranks: Option<Value>,
    pub common_name: Option<String>,
    pub aphia_id: Option<i64>,
    pub rationale: Option<String>,
    /// Role of the reviewer (recreational user by default; EXPERT when acting as one).
    pub reviewer_role: Option<String>,
}

/// Applies a user review: appends a review row, an identification (for corrections) and
/// updates the cached verification state. Nothing is overwritten.
pub fn review_identification(db: &Db, req: &ReviewRequest) -> AppResult<Encounter> {
    let enc = repo::get_encounter(db, &req.encounter_id)?;
    let current: Option<Identification> = enc.identification.clone();
    let from_state = enc.verification_state.clone();
    let expert = is_expert(req.reviewer_role.as_deref());
    let to_state = match req.action {
        ReviewAction::Reject => "REJECTED",
        ReviewAction::Confirm | ReviewAction::Correct => confirmed_state(expert),
    };

    match req.action {
        // Append-only: confirming never edits the AI proposal. The person's agreement is a new
        // identification (same taxon) that supersedes it, so both remain in the history.
        ReviewAction::Confirm => {
            let c = current
                .as_ref()
                .ok_or_else(|| AppError::Invalid("there is no identification to confirm".into()))?;
            repo::add_identification(
                db,
                &NewIdentification {
                    subject_type: "ENCOUNTER".into(),
                    subject_id: enc.id.clone(),
                    taxon_id: c.taxon_id.clone(),
                    ranks: c.ranks.clone(),
                    display_name: c.display_name.clone(),
                    display_rank: c.display_rank.clone(),
                    common_name: c.common_name.clone(),
                    aphia_id: c.aphia_id,
                    alternatives: json!([]),
                    source: if expert { "REVIEWER" } else { "USER" }.into(),
                    model_family: None,
                    model_version: None,
                    calibrated: false,
                    verification_state: to_state.into(),
                    rationale: req.rationale.clone(),
                },
            )?;
        }
        // Rejection is recorded as a review and on the encounter; identifications are untouched.
        ReviewAction::Reject => {}
        ReviewAction::Correct => {
            let display_name = req
                .display_name
                .clone()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| AppError::Invalid("a corrected name is required".into()))?;
            let rank = req.display_rank.clone();
            let ranks = req.ranks.clone().unwrap_or_else(|| match &rank {
                Some(r) => json!({ r: { "name": display_name, "confidence": 1.0 } }),
                None => json!({}),
            });
            repo::add_identification(
                db,
                &NewIdentification {
                    subject_type: "ENCOUNTER".into(),
                    subject_id: enc.id.clone(),
                    taxon_id: None,
                    ranks,
                    display_name,
                    display_rank: rank,
                    common_name: req.common_name.clone(),
                    aphia_id: req.aphia_id,
                    alternatives: json!([]),
                    source: if expert { "REVIEWER" } else { "USER" }.into(),
                    model_family: None,
                    model_version: None,
                    calibrated: true,
                    verification_state: to_state.into(),
                    rationale: req.rationale.clone(),
                },
            )?;
        }
    }
    record_review(
        db,
        &enc.id,
        &from_state,
        to_state,
        req.rationale.as_deref(),
        req.reviewer_role.as_deref(),
        json!({
            "action": format!("{:?}", req.action).to_lowercase(), "from": from_state, "to": to_state,
            "rationale": req.rationale
        }),
    )?;
    repo::get_encounter(db, &enc.id)
}

pub(crate) fn is_expert(reviewer_role: Option<&str>) -> bool {
    matches!(reviewer_role, Some("EXPERT") | Some("REVIEWER"))
}

/// The state a person's agreement or correction puts an encounter in.
pub(crate) fn confirmed_state(expert: bool) -> &'static str {
    if expert {
        "EXPERT_VERIFIED"
    } else {
        "USER_CONFIRMED"
    }
}

/// Appends the review row, caches the encounter's new state and records it in provenance.
pub(crate) fn record_review(
    db: &Db,
    encounter_id: &str,
    from_state: &str,
    to_state: &str,
    rationale: Option<&str>,
    reviewer_role: Option<&str>,
    details: Value,
) -> AppResult<()> {
    repo::add_review(
        db,
        "ENCOUNTER",
        encounter_id,
        Some(from_state),
        to_state,
        rationale,
        reviewer_role,
    )?;
    repo::set_encounter_state(db, encounter_id, to_state)?;
    provenance::record(
        db,
        NewEvent::user("ENCOUNTER", encounter_id, "REVIEWED").details(details),
    )?;
    Ok(())
}

pub const ENCOUNTER_KINDS: &[&str] = &[
    "ANIMAL_SIGHTING",
    "REEF_FEATURE",
    "DIVER",
    "DEBRIS",
    "OTHER",
];

/// A person changes what kind of thing an encounter is (e.g. the detector called a coral
/// "fish"). Recorded in provenance with the previous kind; AI output is never relabelled silently.
pub fn reclassify_encounter(
    db: &Db,
    id: &str,
    kind: &str,
    rationale: Option<&str>,
) -> AppResult<Encounter> {
    if !ENCOUNTER_KINDS.contains(&kind) {
        return Err(AppError::Invalid(format!("unknown encounter kind {kind}")));
    }
    let enc = repo::get_encounter(db, id)?;
    if enc.kind == kind {
        return Ok(enc);
    }
    db.lock().execute(
        "UPDATE encounters SET kind = ?1, updated_at = ?2, version = version + 1 WHERE id = ?3",
        rusqlite::params![kind, crate::db::now(), id],
    )?;
    provenance::record(
        db,
        NewEvent::user("ENCOUNTER", id, "RECLASSIFIED")
            .details(json!({ "from": enc.kind, "to": kind, "rationale": rationale })),
    )?;
    repo::get_encounter(db, id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seed(db: &Db) {
        db.lock().execute(
            "INSERT INTO media_assets (id, kind, file_name, file_size_bytes, original_path, imported_at, created_at, updated_at)
             VALUES ('m1', 'VIDEO', 'a.mp4', 1, '/a.mp4', 'x', 'x', 'x')",
            [],
        ).unwrap();
    }

    #[test]
    fn imports_worker_analysis_and_reviews_identifications() {
        let db = Db::open_in_memory().unwrap();
        seed(&db);
        let tmp = tempfile::tempdir().unwrap();
        let track_path = tmp.path().join("t1.json");
        std::fs::write(
            &track_path,
            json!({
                "track_id": "t1", "category": "turtle", "start_s": 8.5, "end_s": 12.0, "confidence": 0.7,
                "tracking_quality": "GOOD",
                "frames": [{"t_s": 8.5, "bbox": [0.1, 0.2, 0.3, 0.3], "polygon": [[0.1,0.2],[0.4,0.2],[0.4,0.5]]}],
                "provenance": {"tracker": {"family": "mock"}}
            })
            .to_string(),
        )
        .unwrap();
        let analysis_path = tmp.path().join("analysis.json");
        std::fs::write(
            &analysis_path,
            json!({
                "mock": true, "detection_count": 12,
                "provenance": {"detector": {"family": "mock-detector", "checkpoint": "mock-1"}, "classifier": {"family": "mock-cls", "version": "1"}},
                "settings": {"sample_fps": 1},
                "encounters": [{
                    "encounter_id": "e1", "category": "turtle", "kind": "ANIMAL_SIGHTING", "start_s": 8.6, "end_s": 11.9,
                    "mean_score": 0.66, "seed": {"t_s": 9.0, "box": [0.1,0.2,0.3,0.3]},
                    "track": {"track_id": "t1", "path": track_path.to_string_lossy(), "thumbnail_path": null, "quality": "GOOD", "start_s": 8.5, "end_s": 12.0, "confidence": 0.7},
                    "identification": {"ranks": {"genus": {"name": "Chelonia", "confidence": 0.82}, "species": {"name": "Chelonia mydas", "confidence": 0.41}},
                                       "display_name": "Chelonia sp.", "display_rank": "genus", "alternatives": [], "calibrated": false},
                    "embedding_path": null, "shape": null,
                    "condition": {"flags": {"possible_bleaching": {"score": 0.71, "flag": true, "threshold": 0.5}},
                                  "mock": true, "verification_state": "AI_UNVERIFIED"}
                }]
            })
            .to_string(),
        )
        .unwrap();
        let run = repo::insert_run(
            &db,
            "m1",
            "job1",
            "analyze_video",
            tmp.path().to_str().unwrap(),
            &json!({}),
        )
        .unwrap();
        let imported = import_analysis(&db, &run.id, &analysis_path).unwrap();
        assert_eq!(imported.encounters.len(), 1);
        assert!(imported.mock);
        let e = &imported.encounters[0];
        assert_eq!(e.id, "e1");
        assert_eq!(e.start_s, 8.5);
        assert_eq!(e.primary_track_id.as_deref(), Some("t1"));
        let ident = e.identification.as_ref().unwrap();
        assert_eq!(ident.display_name, "Chelonia sp.");
        assert_eq!(ident.verification_state, "AI_UNVERIFIED");
        assert_eq!(ident.model_family.as_deref(), Some("mock-cls"));
        assert!(!ident.calibrated);
        let cond = e.condition_suggestion.as_ref().unwrap();
        assert_eq!(cond["flags"]["possible_bleaching"]["flag"], json!(true));
        assert_eq!(cond["verification_state"], json!("AI_UNVERIFIED"));
        let track = repo::get_track(&db, "t1").unwrap();
        assert_eq!(track.frame_count, 1);
        assert_eq!(track.bbox_first, Some(json!([0.1, 0.2, 0.3, 0.3])));

        let corrected = review_identification(
            &db,
            &ReviewRequest {
                encounter_id: "e1".into(),
                action: ReviewAction::Correct,
                display_name: Some("Eretmochelys imbricata".into()),
                display_rank: Some("species".into()),
                ranks: None,
                common_name: Some("Hawksbill turtle".into()),
                aphia_id: Some(137207),
                rationale: Some("serrated shell edge".into()),
                reviewer_role: None,
            },
        )
        .unwrap();
        assert_eq!(corrected.verification_state, "USER_CONFIRMED");
        let now = corrected.identification.unwrap();
        assert_eq!(now.display_name, "Eretmochelys imbricata");
        assert_eq!(now.source, "USER");
        assert_eq!(
            repo::identification_history(&db, "ENCOUNTER", "e1")
                .unwrap()
                .len(),
            2
        );
        assert_eq!(repo::reviews_for(&db, "ENCOUNTER", "e1").unwrap().len(), 1);

        let rejected = review_identification(
            &db,
            &ReviewRequest {
                encounter_id: "e1".into(),
                action: ReviewAction::Reject,
                display_name: None,
                display_rank: None,
                ranks: None,
                common_name: None,
                aphia_id: None,
                rationale: None,
                reviewer_role: None,
            },
        )
        .unwrap();
        assert_eq!(rejected.verification_state, "REJECTED");
        // The identifications themselves are never edited by a review.
        assert_eq!(
            rejected.identification.unwrap().verification_state,
            "USER_CONFIRMED"
        );
        assert_eq!(
            repo::identification_history(&db, "ENCOUNTER", "e1")
                .unwrap()
                .iter()
                .filter(|i| i.source == "AI")
                .map(|i| i.verification_state.as_str())
                .collect::<Vec<_>>(),
            vec!["AI_UNVERIFIED"]
        );
        let events = provenance::for_subject(&db, "ENCOUNTER", "e1").unwrap();
        assert!(
            events
                .iter()
                .any(|e| e.event_type == "AI_GENERATED" && e.actor_type == "MODEL")
        );
        assert_eq!(
            events.iter().filter(|e| e.event_type == "REVIEWED").count(),
            2
        );
    }

    /// Writes a run's `analysis.json` from `(id, category, x, visible frames)` and imports it.
    /// Seeds follow `x`, so equal `x` means the same detection.
    fn import_run(
        db: &Db,
        dir: &Path,
        run_name: &str,
        found: &[(&str, &str, f64, usize)],
    ) -> ImportedAnalysis {
        let encounters: Vec<Value> = found
            .iter()
            .map(|(id, category, x, visible)| {
                let path = dir.join(format!("{id}.json"));
                let frames: Vec<Value> = (0..10)
                    .map(|k| {
                        json!({ "t_s": k as f64 * 0.2, "bbox": [x, 0.2, 0.1, 0.1], "visible": k < *visible })
                    })
                    .collect();
                std::fs::write(&path, json!({ "frames": frames }).to_string()).unwrap();
                json!({
                    "encounter_id": id, "category": category, "kind": "ANIMAL_SIGHTING",
                    "start_s": 0.0, "end_s": 2.0, "mean_score": 0.6,
                    "seed": {"t_s": 1.0, "box": [x, 0.2, 0.1, 0.1]},
                    "track": {"track_id": format!("t-{id}"), "path": path.to_string_lossy()},
                    "identification": {"display_name": "Teleostei (class)"}
                })
            })
            .collect();
        let path = dir.join(format!("{run_name}.json"));
        std::fs::write(
            &path,
            json!({ "detection_count": 9, "encounters": encounters }).to_string(),
        )
        .unwrap();
        let run = repo::insert_run(db, "m1", run_name, "analyze_video", "/ws", &json!({})).unwrap();
        import_analysis(db, &run.id, &path).unwrap()
    }

    #[test]
    fn rerun_does_not_repeat_reviewed_encounters() {
        let db = Db::open_in_memory().unwrap();
        seed(&db);
        let tmp = tempfile::tempdir().unwrap();
        let ids = |db: &Db| {
            let mut ids: Vec<String> = repo::encounters_for_media(db, "m1")
                .unwrap()
                .into_iter()
                .map(|e| e.id)
                .collect();
            ids.sort();
            ids
        };

        let first = import_run(
            &db,
            tmp.path(),
            "run1",
            &[
                ("a1", "fish", 0.1, 10),
                ("b1", "fish", 0.4, 10),
                ("c1", "hard coral", 0.7, 10),
                ("d1", "fish", 0.1, 0), // hidden: a1 already outlines this fish
                ("e1", "fish", 0.9, 0), // the tracker lost it, nothing else shows it
            ],
        );
        assert_eq!(first.encounters.len(), 4);
        assert_eq!(ids(&db), ["a1", "b1", "c1", "e1"]);

        repo::set_encounter_state(&db, "a1", "USER_CONFIRMED").unwrap();
        repo::set_encounter_state(&db, "c1", "REJECTED").unwrap();
        import_run(
            &db,
            tmp.path(),
            "run2",
            &[
                ("a2", "fish", 0.1, 10),
                ("b2", "fish", 0.4, 10),
                ("c2", "hard coral", 0.7, 10),
                ("f2", "fish", 0.55, 10),
            ],
        );
        // Reviewed a1 and c1 stay and are not repeated; untouched b1 and e1 are replaced.
        assert_eq!(ids(&db), ["a1", "b2", "c1", "f2"]);
        assert_eq!(
            repo::get_encounter(&db, "c1").unwrap().verification_state,
            "REJECTED"
        );
        let again: Vec<_> = provenance::for_subject(&db, "ENCOUNTER", "a1")
            .unwrap()
            .into_iter()
            .filter(|e| e.event_type == "FOUND_AGAIN")
            .collect();
        assert_eq!(again.len(), 1);
        let details = again[0].details.as_ref().unwrap();
        assert_eq!(details["not_added"], json!("a2"));
        assert_eq!(details["matched_by"], json!("seed_detection"));
    }
}
