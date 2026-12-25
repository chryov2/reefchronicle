use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::models::json_value;
use super::{Db, new_id, not_found, now};
use crate::error::{AppError, AppResult};

pub const VERIFICATION_STATES: &[&str] = &[
    "AI_UNVERIFIED",
    "USER_CONFIRMED",
    "COMMUNITY_REVIEWED",
    "EXPERT_VERIFIED",
    "REJECTED",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AnalysisRun {
    pub id: String,
    pub media_asset_id: String,
    pub job_id: Option<String>,
    pub kind: String,
    pub status: String,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub model_manifest: Option<Value>,
    pub mock: bool,
    pub workspace_dir: String,
    pub analysis_path: Option<String>,
    pub detection_count: i64,
    pub encounter_count: i64,
    pub settings: Option<Value>,
    pub timings: Option<Value>,
    pub error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Encounter {
    pub id: String,
    pub dive_id: Option<String>,
    pub media_asset_id: String,
    pub analysis_run_id: Option<String>,
    pub kind: String,
    pub category: String,
    pub start_s: f64,
    pub end_s: f64,
    pub confidence: Option<f64>,
    pub primary_track_id: Option<String>,
    pub thumbnail_path: Option<String>,
    pub seed_box: Option<Value>,
    pub notes: Option<String>,
    pub mock: bool,
    pub verification_state: String,
    pub visibility: String,
    pub passport_added_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub version: i64,
    /// AI condition suggestion (possible bleaching), never verified truth (ADR 0017).
    #[serde(default)]
    pub condition_suggestion: Option<Value>,
    /// Current identification (joined), if any.
    #[serde(default)]
    pub identification: Option<Identification>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VideoTrack {
    pub id: String,
    pub media_asset_id: String,
    pub analysis_run_id: Option<String>,
    pub encounter_id: Option<String>,
    pub category: String,
    pub start_s: f64,
    pub end_s: f64,
    pub frame_count: i64,
    pub confidence: Option<f64>,
    pub tracking_quality: Option<String>,
    pub origin: String,
    pub geometry_path: String,
    pub embedding_path: Option<String>,
    pub shape_descriptor: Option<Value>,
    pub thumbnail_path: Option<String>,
    pub bbox_first: Option<Value>,
    pub provenance: Option<Value>,
    pub mock: bool,
    pub verification_state: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Identification {
    pub id: String,
    pub subject_type: String,
    pub subject_id: String,
    pub taxon_id: Option<String>,
    pub ranks: Value,
    pub display_name: String,
    pub display_rank: Option<String>,
    pub common_name: Option<String>,
    pub aphia_id: Option<i64>,
    pub alternatives: Value,
    pub source: String,
    pub model_family: Option<String>,
    pub model_version: Option<String>,
    pub calibrated: bool,
    pub verification_state: String,
    pub created_by_user_id: Option<String>,
    pub supersedes_id: Option<String>,
    pub rationale: Option<String>,
    pub is_current: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Review {
    pub id: String,
    pub subject_type: String,
    pub subject_id: String,
    pub reviewer_user_id: Option<String>,
    pub reviewer_role: Option<String>,
    pub from_state: Option<String>,
    pub to_state: String,
    pub rationale: Option<String>,
    pub created_at: String,
}

// ── Analysis runs ────────────────────────────────────────────────────────────

const RUN_COLS: &str = "id, media_asset_id, job_id, kind, status, started_at, finished_at, model_manifest, mock,
    workspace_dir, analysis_path, detection_count, encounter_count, settings, timings, error, created_at, updated_at";

fn map_run(r: &Row<'_>) -> rusqlite::Result<AnalysisRun> {
    Ok(AnalysisRun {
        id: r.get(0)?,
        media_asset_id: r.get(1)?,
        job_id: r.get(2)?,
        kind: r.get(3)?,
        status: r.get(4)?,
        started_at: r.get(5)?,
        finished_at: r.get(6)?,
        model_manifest: json_value(r.get(7)?),
        mock: r.get::<_, i64>(8)? != 0,
        workspace_dir: r.get(9)?,
        analysis_path: r.get(10)?,
        detection_count: r.get(11)?,
        encounter_count: r.get(12)?,
        settings: json_value(r.get(13)?),
        timings: json_value(r.get(14)?),
        error: r.get(15)?,
        created_at: r.get(16)?,
        updated_at: r.get(17)?,
    })
}

pub fn insert_run(
    db: &Db,
    media_asset_id: &str,
    job_id: &str,
    kind: &str,
    workspace_dir: &str,
    settings: &Value,
) -> AppResult<AnalysisRun> {
    let id = new_id();
    let ts = now();
    db.lock().execute(
        "INSERT INTO analysis_runs (id, media_asset_id, job_id, kind, status, started_at, workspace_dir, settings, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 'RUNNING', ?5, ?6, ?7, ?5, ?5)",
        params![id, media_asset_id, job_id, kind, ts, workspace_dir, settings.to_string()],
    )?;
    get_run(db, &id)
}

pub fn get_run(db: &Db, id: &str) -> AppResult<AnalysisRun> {
    db.lock()
        .query_row(
            &format!("SELECT {RUN_COLS} FROM analysis_runs WHERE id = ?1"),
            [id],
            map_run,
        )
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => not_found("analysis run", id),
            other => other.into(),
        })
}

pub fn run_for_job(db: &Db, job_id: &str) -> AppResult<Option<AnalysisRun>> {
    Ok(db
        .lock()
        .query_row(
            &format!("SELECT {RUN_COLS} FROM analysis_runs WHERE job_id = ?1 ORDER BY created_at DESC LIMIT 1"),
            [job_id],
            map_run,
        )
        .optional()?)
}

pub fn runs_for_media(db: &Db, media_asset_id: &str) -> AppResult<Vec<AnalysisRun>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(&format!(
        "SELECT {RUN_COLS} FROM analysis_runs WHERE media_asset_id = ?1 ORDER BY created_at DESC"
    ))?;
    let rows = stmt.query_map([media_asset_id], map_run)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[allow(clippy::too_many_arguments)]
pub fn finish_run(
    db: &Db,
    id: &str,
    status: &str,
    analysis_path: Option<&str>,
    manifest: Option<&Value>,
    mock: bool,
    detection_count: i64,
    encounter_count: i64,
    timings: Option<&Value>,
    error: Option<&str>,
) -> AppResult<AnalysisRun> {
    let ts = now();
    db.lock().execute(
        "UPDATE analysis_runs SET status = ?1, finished_at = ?2, analysis_path = COALESCE(?3, analysis_path),
            model_manifest = COALESCE(?4, model_manifest), mock = ?5, detection_count = ?6, encounter_count = ?7,
            timings = COALESCE(?8, timings), error = ?9, updated_at = ?2 WHERE id = ?10",
        params![
            status,
            ts,
            analysis_path,
            manifest.map(|v| v.to_string()),
            mock as i64,
            detection_count,
            encounter_count,
            timings.map(|v| v.to_string()),
            error,
            id
        ],
    )?;
    get_run(db, id)
}

// ── Encounters ───────────────────────────────────────────────────────────────

const ENC_COLS: &str = "e.id, e.dive_id, e.media_asset_id, e.analysis_run_id, e.kind, e.category, e.start_s, e.end_s,
    e.confidence, e.primary_track_id, e.thumbnail_path, e.seed_box, e.notes, e.mock, e.verification_state,
    e.visibility, e.passport_added_at, e.created_at, e.updated_at, e.version, e.condition_suggestion";

fn map_encounter(r: &Row<'_>) -> rusqlite::Result<Encounter> {
    Ok(Encounter {
        id: r.get(0)?,
        dive_id: r.get(1)?,
        media_asset_id: r.get(2)?,
        analysis_run_id: r.get(3)?,
        kind: r.get(4)?,
        category: r.get(5)?,
        start_s: r.get(6)?,
        end_s: r.get(7)?,
        confidence: r.get(8)?,
        primary_track_id: r.get(9)?,
        thumbnail_path: r.get(10)?,
        seed_box: json_value(r.get(11)?),
        notes: r.get(12)?,
        mock: r.get::<_, i64>(13)? != 0,
        verification_state: r.get(14)?,
        visibility: r.get(15)?,
        passport_added_at: r.get(16)?,
        created_at: r.get(17)?,
        updated_at: r.get(18)?,
        version: r.get(19)?,
        condition_suggestion: json_value(r.get(20)?),
        identification: None,
    })
}

#[derive(Debug, Clone, Default)]
pub struct NewEncounter {
    pub id: Option<String>,
    pub dive_id: Option<String>,
    pub media_asset_id: String,
    pub analysis_run_id: Option<String>,
    pub kind: String,
    pub category: String,
    pub start_s: f64,
    pub end_s: f64,
    pub confidence: Option<f64>,
    pub primary_track_id: Option<String>,
    pub thumbnail_path: Option<String>,
    pub seed_box: Option<Value>,
    pub mock: bool,
    pub condition_suggestion: Option<Value>,
}

pub fn insert_encounter(db: &Db, e: &NewEncounter) -> AppResult<Encounter> {
    let id = e.id.clone().unwrap_or_else(new_id);
    let ts = now();
    db.lock().execute(
        "INSERT INTO encounters (id, dive_id, media_asset_id, analysis_run_id, kind, category, start_s, end_s,
            confidence, primary_track_id, thumbnail_path, seed_box, mock, created_at, updated_at,
            condition_suggestion)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14, ?15)",
        params![
            id,
            e.dive_id,
            e.media_asset_id,
            e.analysis_run_id,
            e.kind,
            e.category,
            e.start_s,
            e.end_s,
            e.confidence,
            e.primary_track_id,
            e.thumbnail_path,
            e.seed_box.as_ref().map(|v| v.to_string()),
            e.mock as i64,
            ts,
            e.condition_suggestion.as_ref().map(|v| v.to_string())
        ],
    )?;
    get_encounter(db, &id)
}

fn with_identification(db: &Db, mut e: Encounter) -> AppResult<Encounter> {
    e.identification = current_identification(db, "ENCOUNTER", &e.id)?;
    Ok(e)
}

pub fn get_encounter(db: &Db, id: &str) -> AppResult<Encounter> {
    let e = db
        .lock()
        .query_row(
            &format!(
                "SELECT {ENC_COLS} FROM encounters e WHERE e.id = ?1 AND e.deleted_at IS NULL"
            ),
            [id],
            map_encounter,
        )
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => not_found("encounter", id),
            other => other.into(),
        })?;
    with_identification(db, e)
}

pub fn encounters_for_media(db: &Db, media_asset_id: &str) -> AppResult<Vec<Encounter>> {
    let rows: Vec<Encounter> = {
        let conn = db.lock();
        let mut stmt = conn.prepare(&format!(
            "SELECT {ENC_COLS} FROM encounters e WHERE e.media_asset_id = ?1 AND e.deleted_at IS NULL
             ORDER BY e.start_s"
        ))?;
        let rows = stmt.query_map([media_asset_id], map_encounter)?;
        rows.collect::<Result<_, _>>()?
    };
    rows.into_iter()
        .map(|e| with_identification(db, e))
        .collect()
}

pub fn encounters_for_dive(db: &Db, dive_id: &str) -> AppResult<Vec<Encounter>> {
    let rows: Vec<Encounter> = {
        let conn = db.lock();
        let mut stmt = conn.prepare(&format!(
            "SELECT {ENC_COLS} FROM encounters e WHERE e.dive_id = ?1 AND e.deleted_at IS NULL
             ORDER BY e.media_asset_id, e.start_s"
        ))?;
        let rows = stmt.query_map([dive_id], map_encounter)?;
        rows.collect::<Result<_, _>>()?
    };
    rows.into_iter()
        .map(|e| with_identification(db, e))
        .collect()
}

/// All non-deleted encounters (for the passport and dive summaries).
pub fn all_encounters(db: &Db) -> AppResult<Vec<Encounter>> {
    let rows: Vec<Encounter> = {
        let conn = db.lock();
        let mut stmt = conn.prepare(&format!(
            "SELECT {ENC_COLS} FROM encounters e WHERE e.deleted_at IS NULL ORDER BY e.created_at"
        ))?;
        let rows = stmt.query_map([], map_encounter)?;
        rows.collect::<Result<_, _>>()?
    };
    rows.into_iter()
        .map(|e| with_identification(db, e))
        .collect()
}

pub fn set_encounter_state(db: &Db, id: &str, state: &str) -> AppResult<()> {
    if !VERIFICATION_STATES.contains(&state) {
        return Err(AppError::Invalid(format!(
            "unknown verification state {state}"
        )));
    }
    db.lock().execute(
        "UPDATE encounters SET verification_state = ?1, updated_at = ?2, version = version + 1 WHERE id = ?3",
        params![state, now(), id],
    )?;
    Ok(())
}

pub fn set_encounter_notes(db: &Db, id: &str, notes: Option<&str>) -> AppResult<()> {
    db.lock().execute(
        "UPDATE encounters SET notes = ?1, updated_at = ?2, version = version + 1 WHERE id = ?3",
        params![notes, now(), id],
    )?;
    Ok(())
}

pub fn set_encounter_passport(db: &Db, id: &str, added: bool) -> AppResult<()> {
    let ts = now();
    db.lock().execute(
        "UPDATE encounters SET passport_added_at = ?1, updated_at = ?2, version = version + 1 WHERE id = ?3",
        params![if added { Some(ts.clone()) } else { None }, ts, id],
    )?;
    Ok(())
}

pub fn set_encounter_dive(db: &Db, media_asset_id: &str, dive_id: Option<&str>) -> AppResult<()> {
    db.lock().execute(
        "UPDATE encounters SET dive_id = ?1, updated_at = ?2 WHERE media_asset_id = ?3",
        params![dive_id, now(), media_asset_id],
    )?;
    Ok(())
}

pub fn delete_encounter(db: &Db, id: &str) -> AppResult<()> {
    let changed = db.lock().execute(
        "UPDATE encounters SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2 AND deleted_at IS NULL",
        params![now(), id],
    )?;
    if changed == 0 {
        return Err(not_found("encounter", id));
    }
    Ok(())
}

/// Encounters of earlier runs that a re-analysis replaces: AI results no person has touched.
const REPLACED_BY_RERUN: &str = "analysis_run_id IS NOT NULL AND analysis_run_id != ?2
    AND verification_state = 'AI_UNVERIFIED' AND passport_added_at IS NULL AND notes IS NULL";

/// Removes still-unverified AI encounters of earlier runs on the same media (a re-analysis
/// replaces them); anything a user touched is kept.
pub fn retire_unverified_encounters(
    db: &Db,
    media_asset_id: &str,
    keep_run_id: &str,
) -> AppResult<usize> {
    Ok(db.lock().execute(
        &format!(
            "UPDATE encounters SET deleted_at = ?3, updated_at = ?3
             WHERE media_asset_id = ?1 AND deleted_at IS NULL AND {REPLACED_BY_RERUN}"
        ),
        params![media_asset_id, keep_run_id, now()],
    )?)
}

/// Encounters that stay when `run_id` replaces the earlier runs' results: reviewed, noted or in
/// the passport, and manual tracks.
pub fn encounters_kept_by_rerun(
    db: &Db,
    media_asset_id: &str,
    run_id: &str,
) -> AppResult<Vec<Encounter>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(&format!(
        "SELECT {ENC_COLS} FROM encounters e WHERE media_asset_id = ?1 AND deleted_at IS NULL
           AND analysis_run_id IS NOT ?2 AND NOT ({REPLACED_BY_RERUN})
         ORDER BY start_s"
    ))?;
    let rows = stmt.query_map(params![media_asset_id, run_id], map_encounter)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

// ── Tracks ───────────────────────────────────────────────────────────────────

const TRACK_COLS: &str = "id, media_asset_id, analysis_run_id, encounter_id, category, start_s, end_s, frame_count,
    confidence, tracking_quality, origin, geometry_path, embedding_path, shape_descriptor, thumbnail_path, bbox_first,
    provenance, mock, verification_state, created_at";

fn map_track(r: &Row<'_>) -> rusqlite::Result<VideoTrack> {
    Ok(VideoTrack {
        id: r.get(0)?,
        media_asset_id: r.get(1)?,
        analysis_run_id: r.get(2)?,
        encounter_id: r.get(3)?,
        category: r.get(4)?,
        start_s: r.get(5)?,
        end_s: r.get(6)?,
        frame_count: r.get(7)?,
        confidence: r.get(8)?,
        tracking_quality: r.get(9)?,
        origin: r.get(10)?,
        geometry_path: r.get(11)?,
        embedding_path: r.get(12)?,
        shape_descriptor: json_value(r.get(13)?),
        thumbnail_path: r.get(14)?,
        bbox_first: json_value(r.get(15)?),
        provenance: json_value(r.get(16)?),
        mock: r.get::<_, i64>(17)? != 0,
        verification_state: r.get(18)?,
        created_at: r.get(19)?,
    })
}

#[derive(Debug, Clone, Default)]
pub struct NewTrack {
    pub id: Option<String>,
    pub media_asset_id: String,
    pub analysis_run_id: Option<String>,
    pub encounter_id: Option<String>,
    pub category: String,
    pub start_s: f64,
    pub end_s: f64,
    pub frame_count: i64,
    pub confidence: Option<f64>,
    pub tracking_quality: Option<String>,
    pub origin: String,
    pub geometry_path: String,
    pub embedding_path: Option<String>,
    pub shape_descriptor: Option<Value>,
    pub thumbnail_path: Option<String>,
    pub bbox_first: Option<Value>,
    pub provenance: Option<Value>,
    pub mock: bool,
}

pub fn insert_track(db: &Db, t: &NewTrack) -> AppResult<VideoTrack> {
    let id = t.id.clone().unwrap_or_else(new_id);
    let ts = now();
    db.lock().execute(
        "INSERT INTO video_tracks (id, media_asset_id, analysis_run_id, encounter_id, category, start_s, end_s,
            frame_count, confidence, tracking_quality, origin, geometry_path, embedding_path, shape_descriptor,
            thumbnail_path, bbox_first, provenance, mock, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?19)",
        params![
            id,
            t.media_asset_id,
            t.analysis_run_id,
            t.encounter_id,
            t.category,
            t.start_s,
            t.end_s,
            t.frame_count,
            t.confidence,
            t.tracking_quality,
            t.origin,
            t.geometry_path,
            t.embedding_path,
            t.shape_descriptor.as_ref().map(|v| v.to_string()),
            t.thumbnail_path,
            t.bbox_first.as_ref().map(|v| v.to_string()),
            t.provenance.as_ref().map(|v| v.to_string()),
            t.mock as i64,
            ts
        ],
    )?;
    get_track(db, &id)
}

pub fn get_track(db: &Db, id: &str) -> AppResult<VideoTrack> {
    db.lock()
        .query_row(
            &format!("SELECT {TRACK_COLS} FROM video_tracks WHERE id = ?1 AND deleted_at IS NULL"),
            [id],
            map_track,
        )
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => not_found("track", id),
            other => other.into(),
        })
}

pub fn tracks_for_media(db: &Db, media_asset_id: &str) -> AppResult<Vec<VideoTrack>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(&format!(
        "SELECT {TRACK_COLS} FROM video_tracks t WHERE t.media_asset_id = ?1 AND t.deleted_at IS NULL
           AND (t.encounter_id IS NULL OR EXISTS (SELECT 1 FROM encounters e WHERE e.id = t.encounter_id AND e.deleted_at IS NULL))
         ORDER BY t.start_s"
    ))?;
    let rows = stmt.query_map([media_asset_id], map_track)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

// ── Identifications (append-only) ───────────────────────────────────────────

const IDENT_COLS: &str = "id, subject_type, subject_id, taxon_id, ranks, display_name, display_rank, common_name,
    aphia_id, alternatives, source, model_family, model_version, calibrated, verification_state, created_by_user_id,
    supersedes_id, rationale, is_current, created_at";

fn map_ident(r: &Row<'_>) -> rusqlite::Result<Identification> {
    Ok(Identification {
        id: r.get(0)?,
        subject_type: r.get(1)?,
        subject_id: r.get(2)?,
        taxon_id: r.get(3)?,
        ranks: json_value(r.get(4)?).unwrap_or(Value::Object(Default::default())),
        display_name: r.get(5)?,
        display_rank: r.get(6)?,
        common_name: r.get(7)?,
        aphia_id: r.get(8)?,
        alternatives: json_value(r.get(9)?).unwrap_or(Value::Array(vec![])),
        source: r.get(10)?,
        model_family: r.get(11)?,
        model_version: r.get(12)?,
        calibrated: r.get::<_, i64>(13)? != 0,
        verification_state: r.get(14)?,
        created_by_user_id: r.get(15)?,
        supersedes_id: r.get(16)?,
        rationale: r.get(17)?,
        is_current: r.get::<_, i64>(18)? != 0,
        created_at: r.get(19)?,
    })
}

#[derive(Debug, Clone, Default)]
pub struct NewIdentification {
    pub subject_type: String,
    pub subject_id: String,
    pub taxon_id: Option<String>,
    pub ranks: Value,
    pub display_name: String,
    pub display_rank: Option<String>,
    pub common_name: Option<String>,
    pub aphia_id: Option<i64>,
    pub alternatives: Value,
    /// AI | USER | REVIEWER
    pub source: String,
    pub model_family: Option<String>,
    pub model_version: Option<String>,
    pub calibrated: bool,
    pub verification_state: String,
    pub rationale: Option<String>,
}

/// Appends an identification and marks the previous current one as superseded (never edited).
pub fn add_identification(db: &Db, n: &NewIdentification) -> AppResult<Identification> {
    if !VERIFICATION_STATES.contains(&n.verification_state.as_str()) {
        return Err(AppError::Invalid(format!(
            "unknown verification state {}",
            n.verification_state
        )));
    }
    let id = new_id();
    let ts = now();
    let mut conn = db.lock();
    let tx = conn.transaction()?;
    let previous: Option<String> = tx
        .query_row(
            "SELECT id FROM taxonomic_identifications WHERE subject_type = ?1 AND subject_id = ?2 AND is_current = 1",
            params![n.subject_type, n.subject_id],
            |r| r.get(0),
        )
        .optional()?;
    tx.execute(
        "UPDATE taxonomic_identifications SET is_current = 0 WHERE subject_type = ?1 AND subject_id = ?2",
        params![n.subject_type, n.subject_id],
    )?;
    tx.execute(
        "INSERT INTO taxonomic_identifications (id, subject_type, subject_id, taxon_id, ranks, display_name,
            display_rank, common_name, aphia_id, alternatives, source, model_family, model_version, calibrated,
            verification_state, supersedes_id, rationale, is_current, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, 1, ?18)",
        params![
            id,
            n.subject_type,
            n.subject_id,
            n.taxon_id,
            n.ranks.to_string(),
            n.display_name,
            n.display_rank,
            n.common_name,
            n.aphia_id,
            n.alternatives.to_string(),
            n.source,
            n.model_family,
            n.model_version,
            n.calibrated as i64,
            n.verification_state,
            previous,
            n.rationale,
            ts
        ],
    )?;
    tx.commit()?;
    drop(conn);
    get_identification(db, &id)
}

pub fn get_identification(db: &Db, id: &str) -> AppResult<Identification> {
    db.lock()
        .query_row(
            &format!("SELECT {IDENT_COLS} FROM taxonomic_identifications WHERE id = ?1"),
            [id],
            map_ident,
        )
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => not_found("identification", id),
            other => other.into(),
        })
}

pub fn current_identification(
    db: &Db,
    subject_type: &str,
    subject_id: &str,
) -> AppResult<Option<Identification>> {
    Ok(db
        .lock()
        .query_row(
            &format!(
                "SELECT {IDENT_COLS} FROM taxonomic_identifications
                 WHERE subject_type = ?1 AND subject_id = ?2 AND is_current = 1"
            ),
            params![subject_type, subject_id],
            map_ident,
        )
        .optional()?)
}

pub fn identification_history(
    db: &Db,
    subject_type: &str,
    subject_id: &str,
) -> AppResult<Vec<Identification>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(&format!(
        "SELECT {IDENT_COLS} FROM taxonomic_identifications WHERE subject_type = ?1 AND subject_id = ?2
         ORDER BY created_at DESC"
    ))?;
    let rows = stmt.query_map(params![subject_type, subject_id], map_ident)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

// ── Reviews (append-only) ───────────────────────────────────────────────────

pub fn add_review(
    db: &Db,
    subject_type: &str,
    subject_id: &str,
    from_state: Option<&str>,
    to_state: &str,
    rationale: Option<&str>,
    reviewer_role: Option<&str>,
) -> AppResult<Review> {
    let id = new_id();
    let ts = now();
    db.lock().execute(
        "INSERT INTO reviews (id, subject_type, subject_id, reviewer_role, from_state, to_state, rationale, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![id, subject_type, subject_id, reviewer_role, from_state, to_state, rationale, ts],
    )?;
    Ok(Review {
        id,
        subject_type: subject_type.into(),
        subject_id: subject_id.into(),
        reviewer_user_id: None,
        reviewer_role: reviewer_role.map(str::to_string),
        from_state: from_state.map(str::to_string),
        to_state: to_state.into(),
        rationale: rationale.map(str::to_string),
        created_at: ts,
    })
}

pub fn reviews_for(db: &Db, subject_type: &str, subject_id: &str) -> AppResult<Vec<Review>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(
        "SELECT id, subject_type, subject_id, reviewer_user_id, reviewer_role, from_state, to_state, rationale, created_at
         FROM reviews WHERE subject_type = ?1 AND subject_id = ?2 ORDER BY created_at",
    )?;
    let rows = stmt.query_map(params![subject_type, subject_id], |r| {
        Ok(Review {
            id: r.get(0)?,
            subject_type: r.get(1)?,
            subject_id: r.get(2)?,
            reviewer_user_id: r.get(3)?,
            reviewer_role: r.get(4)?,
            from_state: r.get(5)?,
            to_state: r.get(6)?,
            rationale: r.get(7)?,
            created_at: r.get(8)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn seed_media(db: &Db) {
        db.lock().execute(
            "INSERT INTO media_assets (id, kind, file_name, file_size_bytes, original_path, imported_at, created_at, updated_at)
             VALUES ('m1', 'VIDEO', 'a.mp4', 1, '/a.mp4', 'x', 'x', 'x')",
            [],
        ).unwrap();
    }

    #[test]
    fn encounters_tracks_and_append_only_identifications() {
        let db = Db::open_in_memory().unwrap();
        seed_media(&db);
        let run = insert_run(&db, "m1", "job1", "analyze_video", "/ws", &json!({})).unwrap();
        let enc = insert_encounter(
            &db,
            &NewEncounter {
                media_asset_id: "m1".into(),
                analysis_run_id: Some(run.id.clone()),
                kind: "ANIMAL_SIGHTING".into(),
                category: "turtle".into(),
                start_s: 512.3,
                end_s: 540.1,
                confidence: Some(0.71),
                mock: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(enc.verification_state, "AI_UNVERIFIED");
        assert!(enc.identification.is_none());

        let ai = add_identification(
            &db,
            &NewIdentification {
                subject_type: "ENCOUNTER".into(),
                subject_id: enc.id.clone(),
                ranks: json!({"genus": {"name": "Chelonia", "confidence": 0.8}}),
                display_name: "Chelonia sp.".into(),
                display_rank: Some("genus".into()),
                source: "AI".into(),
                verification_state: "AI_UNVERIFIED".into(),
                alternatives: json!([]),
                ..Default::default()
            },
        )
        .unwrap();
        let user = add_identification(
            &db,
            &NewIdentification {
                subject_type: "ENCOUNTER".into(),
                subject_id: enc.id.clone(),
                ranks: json!({"species": {"name": "Chelonia mydas", "confidence": 1.0}}),
                display_name: "Chelonia mydas".into(),
                display_rank: Some("species".into()),
                source: "USER".into(),
                verification_state: "USER_CONFIRMED".into(),
                alternatives: json!([]),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(user.supersedes_id.as_deref(), Some(ai.id.as_str()));
        let current = current_identification(&db, "ENCOUNTER", &enc.id)
            .unwrap()
            .unwrap();
        assert_eq!(current.id, user.id);
        let history = identification_history(&db, "ENCOUNTER", &enc.id).unwrap();
        assert_eq!(history.len(), 2);
        assert!(!get_identification(&db, &ai.id).unwrap().is_current);
        assert_eq!(
            get_encounter(&db, &enc.id)
                .unwrap()
                .identification
                .unwrap()
                .display_name,
            "Chelonia mydas"
        );

        add_review(
            &db,
            "ENCOUNTER",
            &enc.id,
            Some("AI_UNVERIFIED"),
            "USER_CONFIRMED",
            Some("clear shell"),
            None,
        )
        .unwrap();
        set_encounter_state(&db, &enc.id, "USER_CONFIRMED").unwrap();
        assert_eq!(reviews_for(&db, "ENCOUNTER", &enc.id).unwrap().len(), 1);
        assert!(set_encounter_state(&db, &enc.id, "TRUE").is_err());

        let track = insert_track(
            &db,
            &NewTrack {
                media_asset_id: "m1".into(),
                analysis_run_id: Some(run.id.clone()),
                encounter_id: Some(enc.id.clone()),
                category: "turtle".into(),
                start_s: 512.3,
                end_s: 540.1,
                frame_count: 120,
                origin: "AUTO".into(),
                geometry_path: "/ws/tracks/t.json".into(),
                mock: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(tracks_for_media(&db, "m1").unwrap().len(), 1);
        assert_eq!(get_track(&db, &track.id).unwrap().frame_count, 120);

        // A second run retires unverified encounters only.
        let run2 = insert_run(&db, "m1", "job2", "analyze_video", "/ws2", &json!({})).unwrap();
        let unverified = insert_encounter(
            &db,
            &NewEncounter {
                media_asset_id: "m1".into(),
                analysis_run_id: Some(run.id.clone()),
                kind: "REEF_FEATURE".into(),
                category: "hard coral".into(),
                start_s: 1.0,
                end_s: 2.0,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            retire_unverified_encounters(&db, "m1", &run2.id).unwrap(),
            1
        );
        assert!(get_encounter(&db, &unverified.id).is_err());
        assert!(get_encounter(&db, &enc.id).is_ok());
        let done = finish_run(
            &db,
            &run2.id,
            "SUCCEEDED",
            Some("/ws2/analysis.json"),
            None,
            false,
            10,
            0,
            None,
            None,
        )
        .unwrap();
        assert_eq!(done.status, "SUCCEEDED");
        assert_eq!(runs_for_media(&db, "m1").unwrap().len(), 2);
    }
}
