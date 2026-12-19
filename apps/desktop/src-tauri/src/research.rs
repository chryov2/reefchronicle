//! Scientific-validation support: exports a ground-truth dataset from human-confirmed reef
//! observations and runs the worker's `validate_matching` job (appearance vs location vs both).
//!
//! Ground truth = an observation's persistent-entity link that a person established (matched or
//! created as new), never an unreviewed AI proposal. The split unit is the survey (or the dive
//! when no survey was recorded), so frames of one dive never land on both sides.

use std::path::PathBuf;

use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::db::{Db, now};
use crate::error::{AppError, AppResult};
use crate::paths::LibraryPaths;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportResult {
    pub dataset_path: String,
    pub observations: usize,
    pub entities: usize,
    pub surveys: usize,
    pub skipped_unconfirmed: usize,
    pub with_embeddings: usize,
}

pub fn validation_dir(paths: &LibraryPaths) -> PathBuf {
    paths.root.join("validation")
}

/// Writes `<library>/validation/<timestamp>/dataset.json`.
pub fn export_dataset(
    db: &Db,
    paths: &LibraryPaths,
    project_id: Option<&str>,
) -> AppResult<ExportResult> {
    struct Row {
        id: String,
        survey: Option<String>,
        dive: Option<String>,
        observed_at: Option<String>,
        created_at: String,
        entity: Option<String>,
        plot: Option<String>,
        depth: Option<f64>,
        embedding: Option<String>,
        shape: Option<String>,
        taxon_name: Option<String>,
        landmarks: String,
        match_status: String,
        state: String,
    }
    let rows: Vec<Row> = {
        let conn = db.lock();
        let mut stmt = conn.prepare(
            "SELECT id, survey_id, dive_id, observed_at, created_at, entity_id, plot_id, depth_m, embedding_path,
                    shape_descriptor, taxon_name, landmarks, match_status, verification_state
             FROM observations WHERE deleted_at IS NULL AND (?1 IS NULL OR project_id = ?1)
             ORDER BY COALESCE(observed_at, created_at)",
        )?;
        let it = stmt.query_map(params![project_id], |r| {
            Ok(Row {
                id: r.get(0)?,
                survey: r.get(1)?,
                dive: r.get(2)?,
                observed_at: r.get(3)?,
                created_at: r.get(4)?,
                entity: r.get(5)?,
                plot: r.get(6)?,
                depth: r.get(7)?,
                embedding: r.get(8)?,
                shape: r.get(9)?,
                taxon_name: r.get(10)?,
                landmarks: r.get(11)?,
                match_status: r.get(12)?,
                state: r.get(13)?,
            })
        })?;
        it.collect::<Result<_, _>>()?
    };
    let mut out = Vec::new();
    let mut skipped = 0;
    for r in rows {
        let confirmed = matches!(r.match_status.as_str(), "MATCHED" | "NEW_ENTITY")
            && r.state != "AI_UNVERIFIED"
            && r.state != "REJECTED";
        let (Some(entity), true) = (r.entity.clone(), confirmed) else {
            skipped += 1;
            continue;
        };
        let review_time = review_time_s(db, &r.id)?;
        let genus = r
            .taxon_name
            .as_deref()
            .and_then(|n| n.split_whitespace().next())
            .map(str::to_string);
        out.push(json!({
            "observation_id": r.id,
            "survey_id": r.survey.clone().or(r.dive.clone()).unwrap_or_else(|| r.id.clone()),
            "observed_at": r.observed_at.clone().unwrap_or(r.created_at.clone()),
            "true_entity_id": entity,
            "plot_id": r.plot,
            "depth_m": r.depth,
            "embedding_path": r.embedding.filter(|p| std::path::Path::new(p).exists()),
            "shape": r.shape.and_then(|s| serde_json::from_str::<Value>(&s).ok()),
            "taxon": genus.map(|g| json!({ "genus": g })),
            "landmarks": serde_json::from_str::<Value>(&r.landmarks).unwrap_or(json!([])),
            "review_time_s": review_time,
            "ground_truth_source": match r.state.as_str() {
                "EXPERT_VERIFIED" => "expert-confirmed entity link",
                "COMMUNITY_REVIEWED" => "community-reviewed entity link",
                _ => "diver-confirmed entity link",
            },
            "synthetic": false,
        }));
    }
    if out.is_empty() {
        return Err(AppError::Invalid(
            "no confirmed reef observations yet: confirm matches (or create entities) in the observation panel first".into(),
        ));
    }
    let stamp = now().replace([':', '.'], "-");
    let dir = validation_dir(paths).join(&stamp);
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("dataset.json");
    std::fs::write(&path, serde_json::to_vec_pretty(&out)?)?;
    let entities: std::collections::BTreeSet<&str> = out
        .iter()
        .filter_map(|o| o["true_entity_id"].as_str())
        .collect();
    let surveys: std::collections::BTreeSet<&str> =
        out.iter().filter_map(|o| o["survey_id"].as_str()).collect();
    Ok(ExportResult {
        dataset_path: path.to_string_lossy().into(),
        observations: out.len(),
        entities: entities.len(),
        surveys: surveys.len(),
        skipped_unconfirmed: skipped,
        with_embeddings: out
            .iter()
            .filter(|o| !o["embedding_path"].is_null())
            .count(),
    })
}

/// Seconds between the first proposal for an observation and the decision on it (upper bound
/// on active review time, since the reviewer may not have looked right away).
fn review_time_s(db: &Db, observation_id: &str) -> AppResult<Option<f64>> {
    let row: Option<(String, Option<String>)> = db
        .lock()
        .query_row(
            "SELECT MIN(created_at), MAX(decided_at) FROM match_proposals WHERE observation_id = ?1",
            [observation_id],
            |r| Ok((r.get::<_, Option<String>>(0)?.unwrap_or_default(), r.get(1)?)),
        )
        .ok();
    let Some((created, Some(decided))) = row else {
        return Ok(None);
    };
    let parse = |s: &str| chrono::DateTime::parse_from_rfc3339(s).ok();
    Ok(match (parse(&created), parse(&decided)) {
        (Some(a), Some(b)) if b >= a => Some((b - a).num_milliseconds() as f64 / 1000.0),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn insert_obs(
        db: &Db,
        id: &str,
        entity: Option<&str>,
        status: &str,
        state: &str,
        survey: &str,
    ) {
        db.lock()
            .execute(
                "INSERT INTO observations (id, dive_id, entity_id, observed_at, match_status, verification_state, plot_id, depth_m, created_at, updated_at)
                 VALUES (?1, NULL, ?2, '2027-07-14T03:00:00Z', ?3, ?4, NULL, 9.5, 'x', 'x')",
                params![id, entity, status, state],
            )
            .unwrap();
        // No survey or dive recorded: the observation is its own split unit.
        let _ = survey;
    }

    #[test]
    fn exports_only_human_confirmed_links() {
        let db = Db::open_in_memory().unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let paths = LibraryPaths::new(tmp.path());
        db.lock()
            .execute_batch("PRAGMA foreign_keys = OFF;")
            .unwrap();
        insert_obs(&db, "o1", Some("e1"), "MATCHED", "USER_CONFIRMED", "S1");
        insert_obs(&db, "o2", Some("e1"), "NEW_ENTITY", "EXPERT_VERIFIED", "S2");
        insert_obs(&db, "o3", Some("e2"), "PROPOSED", "AI_UNVERIFIED", "S2");
        insert_obs(&db, "o4", None, "UNMATCHED", "AI_UNVERIFIED", "S2");
        let r = export_dataset(&db, &paths, None).unwrap();
        assert_eq!(r.observations, 2);
        assert_eq!(r.skipped_unconfirmed, 2);
        assert_eq!(r.entities, 1);
        let data: Vec<Value> =
            serde_json::from_slice(&std::fs::read(&r.dataset_path).unwrap()).unwrap();
        assert_eq!(
            data[1]["ground_truth_source"],
            "expert-confirmed entity link"
        );
        assert_eq!(data[0]["synthetic"], false);

        let empty = Db::open_in_memory().unwrap();
        assert!(export_dataset(&empty, &paths, None).is_err());
    }
}
