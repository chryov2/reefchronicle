//! Merging the pull feed (`remote_records`) into local records.
//!
//! - **Reviews by others** on records this desktop synced are appended to the local review
//!   history (append-only, with the reviewer's id and server-derived role). They are never
//!   pushed back.
//! - **Server-side edits** to records this desktop owns (a dive edited on the web, an
//!   encounter whose state a reviewer changed) are fast-forwarded only when there is no local
//!   change waiting to be pushed. Otherwise the record stays unmerged and the normal push
//!   conflict flow asks the user; nothing is overwritten silently.
//! - Deletions on the server never delete local data.
//! - Records owned by others (project reef entities and observations) stay in
//!   `remote_records` and are shown read-only (`shared_reef_entities`), never mixed into the
//!   local scientific tables.

use std::collections::HashSet;

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{ENTITY_ORDER, apply_remote_dive, collect_payloads, hash};
use crate::db::analysis as arepo;
use crate::db::provenance::{self, NewEvent};
use crate::db::{Db, now};
use crate::error::AppResult;

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct MergeReport {
    /// Records applied to local data.
    pub merged: usize,
    /// Records left for later because a local change is waiting to be pushed.
    pub deferred: usize,
    /// Records needing no local change (own pushes echoed back, older versions, others' data).
    pub unchanged: usize,
}

struct RemoteRow {
    entity_type: String,
    entity_id: String,
    version: i64,
    operation: String,
    payload: Value,
}

/// Outcome stored in `remote_records.merge_outcome`.
enum Outcome {
    Merged(&'static str),
    Deferred,
    Unchanged(&'static str),
}

pub fn merge_remote(db: &Db) -> AppResult<MergeReport> {
    let rows: Vec<RemoteRow> = {
        let conn = db.lock();
        let mut stmt = conn.prepare(
            "SELECT entity_type, entity_id, version, operation, payload FROM remote_records
             WHERE merged_at IS NULL ORDER BY received_at, entity_type, entity_id",
        )?;
        stmt.query_map([], |r| {
            let payload: Option<String> = r.get(4)?;
            Ok(RemoteRow {
                entity_type: r.get(0)?,
                entity_id: r.get(1)?,
                version: r.get(2)?,
                operation: r.get(3)?,
                payload: payload
                    .and_then(|p| serde_json::from_str(&p).ok())
                    .unwrap_or(Value::Null),
            })
        })?
        .collect::<Result<_, _>>()?
    };
    let mut report = MergeReport::default();
    let mut fast_forwarded: Vec<(String, String, i64)> = Vec::new();
    for row in &rows {
        let outcome = merge_one(db, row, &mut fast_forwarded)?;
        let (merged_at, label) = match outcome {
            Outcome::Merged(l) => {
                report.merged += 1;
                (Some(now()), l)
            }
            Outcome::Deferred => {
                report.deferred += 1;
                (None, "DEFERRED_LOCAL_CHANGE")
            }
            Outcome::Unchanged(l) => {
                report.unchanged += 1;
                (Some(now()), l)
            }
        };
        db.lock().execute(
            "UPDATE remote_records SET merged_at = ?1, merge_outcome = ?2 WHERE entity_type = ?3 AND entity_id = ?4",
            params![merged_at, label, row.entity_type, row.entity_id],
        )?;
    }
    if !fast_forwarded.is_empty() {
        record_fast_forwards(db, &fast_forwarded)?;
    }
    Ok(report)
}

fn merge_one(
    db: &Db,
    row: &RemoteRow,
    fast_forwarded: &mut Vec<(String, String, i64)>,
) -> AppResult<Outcome> {
    if row.entity_type == "review" {
        return merge_review(db, row);
    }
    if !ENTITY_ORDER.contains(&row.entity_type.as_str()) {
        // Others' records (reef entities, observations, projects): shown read-only.
        return Ok(Outcome::Unchanged("REMOTE_ONLY"));
    }
    let known: Option<i64> = db
        .lock()
        .query_row(
            "SELECT remote_version FROM sync_records WHERE entity_type = ?1 AND entity_id = ?2",
            params![row.entity_type, row.entity_id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(known) = known else {
        // Not a record this desktop synced (e.g. created on the web): left on the server.
        return Ok(Outcome::Unchanged("NOT_LOCAL"));
    };
    if row.version <= known {
        return Ok(Outcome::Unchanged("UP_TO_DATE"));
    }
    if row.operation == "DELETE" {
        return Ok(Outcome::Unchanged("DELETED_ON_SERVER_KEPT_LOCALLY"));
    }
    let pending: bool = db.lock().query_row(
        "SELECT COUNT(*) > 0 FROM sync_outbox WHERE entity_type = ?1 AND entity_id = ?2",
        params![row.entity_type, row.entity_id],
        |r| r.get(0),
    )?;
    if pending {
        return Ok(Outcome::Deferred);
    }
    let mut fields: Vec<&str> = Vec::new();
    match row.entity_type.as_str() {
        "dive" if row.payload.is_object() => {
            apply_remote_dive(db, &row.entity_id, &row.payload)?;
            fields.push("dive fields");
        }
        "encounter" => {
            let local = arepo::get_encounter(db, &row.entity_id).ok();
            if let (Some(local), Some(state)) = (
                local,
                row.payload
                    .get("verification_state")
                    .and_then(Value::as_str),
            ) && local.verification_state != state
            {
                arepo::set_encounter_state(db, &row.entity_id, state)?;
                fields.push("verification_state");
            }
            if let Some(notes) = row.payload.get("notes").and_then(Value::as_str) {
                let changed = db.lock().execute(
                    "UPDATE encounters SET notes = ?1, updated_at = ?2
                     WHERE id = ?3 AND COALESCE(notes, '') != ?1",
                    params![notes, now(), row.entity_id],
                )?;
                if changed > 0 {
                    fields.push("notes");
                }
            }
        }
        // Media, telemetry, tracks and identifications are derived on this desktop; the server
        // cannot edit their content (identification states change through reviews, merged
        // separately). Only the known version advances.
        _ => {}
    }
    fast_forwarded.push((row.entity_type.clone(), row.entity_id.clone(), row.version));
    if fields.is_empty() {
        return Ok(Outcome::Unchanged("VERSION_ADVANCED"));
    }
    provenance::record(
        db,
        NewEvent::system(
            &row.entity_type.to_uppercase(),
            &row.entity_id,
            "SYNC_MERGED",
        )
        .details(json!({ "remote_version": row.version, "fields": fields })),
    )?;
    Ok(Outcome::Merged("FAST_FORWARDED"))
}

/// Server subject types → local ones.
fn local_subject_type(server: &str) -> Option<&'static str> {
    match server.to_ascii_lowercase().as_str() {
        "encounter" => Some("ENCOUNTER"),
        "observation" => Some("OBSERVATION"),
        "taxonomic_identification" | "identification" => Some("IDENTIFICATION"),
        _ => None,
    }
}

fn merge_review(db: &Db, row: &RemoteRow) -> AppResult<Outcome> {
    let p = &row.payload;
    let s = |k: &str| {
        p.get(k)
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    };
    let (Some(subject_type), Some(subject_id), Some(to_state)) = (
        s("subject_type")
            .as_deref()
            .and_then(local_subject_type)
            .map(str::to_string),
        s("subject_id"),
        s("to_state"),
    ) else {
        return Ok(Outcome::Unchanged("UNSUPPORTED_SUBJECT"));
    };
    let conn = db.lock();
    let exists: bool = conn.query_row(
        "SELECT COUNT(*) > 0 FROM reviews WHERE id = ?1",
        [&row.entity_id],
        |r| r.get(0),
    )?;
    if exists {
        return Ok(Outcome::Unchanged("ALREADY_LOCAL")); // our own review echoed back
    }
    let table = match subject_type.as_str() {
        "ENCOUNTER" => "encounters",
        "OBSERVATION" => "observations",
        _ => "taxonomic_identifications",
    };
    let subject_local: bool = conn.query_row(
        &format!("SELECT COUNT(*) > 0 FROM {table} WHERE id = ?1"),
        [&subject_id],
        |r| r.get(0),
    )?;
    if !subject_local {
        return Ok(Outcome::Unchanged("NOT_LOCAL"));
    }
    conn.execute(
        "INSERT INTO reviews (id, subject_type, subject_id, reviewer_user_id, reviewer_role, from_state, to_state, rationale, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            row.entity_id,
            subject_type,
            subject_id,
            s("reviewer_user_id").unwrap_or_else(|| "unknown".into()),
            s("reviewer_role"),
            s("from_state"),
            to_state,
            s("rationale"),
            s("created_at").unwrap_or_else(now),
        ],
    )?;
    drop(conn);
    provenance::record(
        db,
        NewEvent::system(&subject_type, &subject_id, "REMOTE_REVIEW_RECEIVED").details(json!({
            "review_id": row.entity_id, "to_state": to_state,
            "reviewer_role": s("reviewer_role"),
        })),
    )?;
    Ok(Outcome::Merged("REVIEW_APPENDED"))
}

/// Advances `sync_records` to the merged server versions and records the current local
/// payload hash, so merged content is not pushed back as a local edit.
fn record_fast_forwards(db: &Db, items: &[(String, String, i64)]) -> AppResult<()> {
    let wanted: HashSet<(&str, &str)> = items
        .iter()
        .map(|(t, i, _)| (t.as_str(), i.as_str()))
        .collect();
    let (payloads, _) = collect_payloads(db)?;
    let hashes: std::collections::HashMap<(String, String), String> = payloads
        .into_iter()
        .filter(|(t, i, _)| wanted.contains(&(t.as_str(), i.as_str())))
        .map(|(t, i, p)| ((t, i), hash(&p)))
        .collect();
    let conn = db.lock();
    for (ty, id, version) in items {
        conn.execute(
            "UPDATE sync_records SET remote_version = ?1, payload_hash = ?2, last_synced_at = ?3
             WHERE entity_type = ?4 AND entity_id = ?5",
            params![
                version,
                hashes.get(&(ty.clone(), id.clone())),
                now(),
                ty,
                id
            ],
        )?;
    }
    Ok(())
}

/// A reef entity shared by another member of the user's projects, read from the pull feed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SharedReefEntity {
    pub id: String,
    pub code: Option<String>,
    pub kind: Option<String>,
    pub status: Option<String>,
    pub project_id: Option<String>,
    pub label: Option<String>,
    pub owner_user_id: Option<String>,
    pub observation_count: usize,
    pub last_observed_at: Option<String>,
    pub version: i64,
    pub received_at: String,
}

/// Reef entities received from the server that are not local records, with the number of
/// server observations linked to each. Read-only.
pub fn shared_reef_entities(db: &Db) -> AppResult<Vec<SharedReefEntity>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(
        "SELECT r.entity_id, r.version, r.payload, r.received_at FROM remote_records r
         WHERE r.entity_type = 'persistent_reef_entity' AND r.operation = 'UPSERT'
           AND NOT EXISTS (SELECT 1 FROM persistent_reef_entities l WHERE l.id = r.entity_id)
         ORDER BY r.received_at DESC",
    )?;
    let entities: Vec<(String, i64, Value, String)> = stmt
        .query_map([], |r| {
            let payload: Option<String> = r.get(2)?;
            Ok((
                r.get(0)?,
                r.get(1)?,
                payload
                    .and_then(|p| serde_json::from_str(&p).ok())
                    .unwrap_or(Value::Null),
                r.get(3)?,
            ))
        })?
        .collect::<Result<_, _>>()?;
    let mut obs_stmt = conn.prepare(
        "SELECT payload FROM remote_records WHERE entity_type = 'observation' AND operation = 'UPSERT'",
    )?;
    let observations: Vec<Value> = obs_stmt
        .query_map([], |r| r.get::<_, Option<String>>(0))?
        .filter_map(|p| p.ok().flatten())
        .filter_map(|p| serde_json::from_str(&p).ok())
        .collect();
    Ok(entities
        .into_iter()
        .map(|(id, version, p, received_at)| {
            let s = |k: &str| p.get(k).and_then(Value::as_str).map(str::to_string);
            let linked: Vec<&Value> = observations
                .iter()
                .filter(|o| o.get("entity_id").and_then(Value::as_str) == Some(id.as_str()))
                .collect();
            let last_observed_at = linked
                .iter()
                .filter_map(|o| o.get("observed_at").and_then(Value::as_str))
                .max()
                .map(str::to_string);
            SharedReefEntity {
                code: s("code"),
                kind: s("kind").or_else(|| s("entity_type")),
                status: s("status"),
                project_id: s("project_id"),
                label: s("label").or_else(|| s("name")),
                owner_user_id: s("owner_user_id"),
                observation_count: linked.len(),
                last_observed_at,
                version,
                received_at,
                id,
            }
        })
        .collect())
}
