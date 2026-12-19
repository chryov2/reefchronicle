use rusqlite::{Row, params};
use serde_json::Value;

use super::models::{ProvenanceEvent, json_value};
use super::{Db, new_id, now};
use crate::error::AppResult;

/// Builder for a provenance event. Append-only: events are never updated or deleted.
#[derive(Debug, Clone, Default)]
pub struct NewEvent {
    pub subject_type: String,
    pub subject_id: String,
    pub event_type: String,
    pub actor_type: String,
    pub actor_id: Option<String>,
    pub model_family: Option<String>,
    pub model_version: Option<String>,
    pub parameters: Option<Value>,
    pub source_media_asset_id: Option<String>,
    pub source_time_s: Option<f64>,
    pub source_frame_index: Option<i64>,
    pub confidence: Option<f64>,
    pub details: Option<Value>,
}

impl NewEvent {
    pub fn system(subject_type: &str, subject_id: &str, event_type: &str) -> Self {
        Self {
            subject_type: subject_type.into(),
            subject_id: subject_id.into(),
            event_type: event_type.into(),
            actor_type: "SYSTEM".into(),
            ..Default::default()
        }
    }

    pub fn user(subject_type: &str, subject_id: &str, event_type: &str) -> Self {
        Self {
            actor_type: "USER".into(),
            ..Self::system(subject_type, subject_id, event_type)
        }
    }

    pub fn details(mut self, details: Value) -> Self {
        self.details = Some(details);
        self
    }
}

const COLUMNS: &str =
    "id, subject_type, subject_id, event_type, actor_type, actor_id, model_family,
    model_version, parameters, source_media_asset_id, source_time_s, source_frame_index, confidence,
    details, created_at";

fn map(r: &Row<'_>) -> rusqlite::Result<ProvenanceEvent> {
    Ok(ProvenanceEvent {
        id: r.get(0)?,
        subject_type: r.get(1)?,
        subject_id: r.get(2)?,
        event_type: r.get(3)?,
        actor_type: r.get(4)?,
        actor_id: r.get(5)?,
        model_family: r.get(6)?,
        model_version: r.get(7)?,
        parameters: json_value(r.get(8)?),
        source_media_asset_id: r.get(9)?,
        source_time_s: r.get(10)?,
        source_frame_index: r.get(11)?,
        confidence: r.get(12)?,
        details: json_value(r.get(13)?),
        created_at: r.get(14)?,
    })
}

pub fn record(db: &Db, e: NewEvent) -> AppResult<String> {
    let id = new_id();
    db.lock().execute(
        "INSERT INTO provenance_events (id, subject_type, subject_id, event_type, actor_type, actor_id,
            model_family, model_version, parameters, source_media_asset_id, source_time_s,
            source_frame_index, confidence, details, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        params![
            id,
            e.subject_type,
            e.subject_id,
            e.event_type,
            e.actor_type,
            e.actor_id,
            e.model_family,
            e.model_version,
            e.parameters.map(|v| v.to_string()),
            e.source_media_asset_id,
            e.source_time_s,
            e.source_frame_index,
            e.confidence,
            e.details.map(|v| v.to_string()),
            now()
        ],
    )?;
    Ok(id)
}

pub fn for_subject(
    db: &Db,
    subject_type: &str,
    subject_id: &str,
) -> AppResult<Vec<ProvenanceEvent>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM provenance_events WHERE subject_type = ?1 AND subject_id = ?2
         ORDER BY created_at, id"
    ))?;
    let rows = stmt.query_map(params![subject_type, subject_id], map)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn events_are_appended_in_order() {
        let db = Db::open_in_memory().unwrap();
        record(
            &db,
            NewEvent::system("MEDIA", "m1", "IMPORTED").details(json!({"path": "/a"})),
        )
        .unwrap();
        record(&db, NewEvent::user("MEDIA", "m1", "EDITED")).unwrap();
        let events = for_subject(&db, "MEDIA", "m1").unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].event_type, "IMPORTED");
        assert_eq!(events[0].details, Some(json!({"path": "/a"})));
        assert_eq!(events[1].actor_type, "USER");
    }
}
