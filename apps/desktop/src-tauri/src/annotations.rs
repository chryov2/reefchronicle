//! A person's own annotations on a video: boxes drawn on one frame (stored as a single-frame
//! MANUAL track and encounter, so they appear in the list, timeline and review like any other)
//! and timestamped notes. Both are the user's claims, not AI output; provenance records them.

use std::path::Path;

use rusqlite::params;
use serde::Serialize;
use serde_json::json;

use crate::analysis::import_manual_track;
use crate::db::analysis as repo;
use crate::db::analysis::Encounter;
use crate::db::provenance::{self, NewEvent};
use crate::db::{Db, media, new_id, now};
use crate::error::{AppError, AppResult};

/// Encounter kind for a category a person typed (mirrors the worker's `encounter_kind`).
pub fn kind_for_category(category: &str) -> &'static str {
    let c = category.trim().to_lowercase();
    const MOBILE: &[&str] = &[
        "turtle",
        "shark",
        "ray",
        "fish",
        "octopus",
        "jellyfish",
        "crustacean",
        "nudibranch",
    ];
    if c == "diver" {
        "DIVER"
    } else if c.contains("debris") {
        "DEBRIS"
    } else if MOBILE.contains(&c.as_str()) {
        "ANIMAL_SIGHTING"
    } else if c.contains("coral")
        || ["sea fan", "anemone", "algae", "restoration structure"].contains(&c.as_str())
    {
        "REEF_FEATURE"
    } else {
        "OTHER"
    }
}

fn valid_box(b: &[f64; 4]) -> bool {
    b.iter().all(|v| v.is_finite())
        && b[0] >= 0.0
        && b[1] >= 0.0
        && b[2] > 0.0
        && b[3] > 0.0
        && b[0] + b[2] <= 1.0 + 1e-6
        && b[1] + b[3] <= 1.0 + 1e-6
}

/// Records a box a person drew on one frame as a user-confirmed encounter.
pub fn mark_frame(
    db: &Db,
    annotations_dir: &Path,
    media_asset_id: &str,
    t_s: f64,
    bbox: [f64; 4],
    category: &str,
) -> AppResult<Encounter> {
    let category = category.trim().to_lowercase();
    if category.is_empty() {
        return Err(AppError::Invalid("a category is required".into()));
    }
    if !valid_box(&bbox) || !t_s.is_finite() || t_s < 0.0 {
        return Err(AppError::Invalid("box or time out of range".into()));
    }
    media::get(db, media_asset_id)?;
    std::fs::create_dir_all(annotations_dir)?;
    let track_id = new_id();
    let path = annotations_dir.join(format!("{track_id}.json"));
    std::fs::write(
        &path,
        serde_json::to_vec(&json!({
            "track_id": track_id,
            "category": category,
            "origin": "MANUAL",
            "start_s": t_s,
            "end_s": t_s,
            "tracking_quality": "MANUAL",
            "frames": [{ "t_s": t_s, "bbox": bbox, "visible": true }],
            "provenance": { "method": "DRAWN", "actor_type": "USER" },
        }))?,
    )?;
    let enc = import_manual_track(db, media_asset_id, &path, None, &category, false)?;
    db.lock().execute(
        "UPDATE encounters SET kind = ?1, verification_state = 'USER_CONFIRMED', updated_at = ?2
         WHERE id = ?3",
        params![kind_for_category(&category), now(), enc.id],
    )?;
    db.lock().execute(
        "UPDATE video_tracks SET verification_state = 'USER_CONFIRMED' WHERE id = ?1",
        params![track_id],
    )?;
    provenance::record(
        db,
        NewEvent {
            source_media_asset_id: Some(media_asset_id.into()),
            source_time_s: Some(t_s),
            ..NewEvent::user("ENCOUNTER", &enc.id, "DRAWN")
        }
        .details(json!({ "bbox": bbox, "category": category })),
    )?;
    repo::get_encounter(db, &enc.id)
}

pub fn set_thumbnail(db: &Db, encounter_id: &str, path: &str) -> AppResult<Encounter> {
    db.lock().execute(
        "UPDATE encounters SET thumbnail_path = ?1 WHERE id = ?2",
        params![path, encounter_id],
    )?;
    db.lock().execute(
        "UPDATE video_tracks SET thumbnail_path = ?1 WHERE encounter_id = ?2",
        params![path, encounter_id],
    )?;
    repo::get_encounter(db, encounter_id)
}

#[derive(Debug, Clone, Serialize)]
pub struct MediaNote {
    pub id: String,
    pub media_asset_id: String,
    pub t_s: f64,
    pub text: String,
    pub created_at: String,
    pub updated_at: String,
}

fn get_note(db: &Db, id: &str) -> AppResult<MediaNote> {
    db.lock()
        .query_row(
            "SELECT id, media_asset_id, t_s, text, created_at, updated_at FROM media_notes
             WHERE id = ?1 AND deleted_at IS NULL",
            [id],
            |r| {
                Ok(MediaNote {
                    id: r.get(0)?,
                    media_asset_id: r.get(1)?,
                    t_s: r.get(2)?,
                    text: r.get(3)?,
                    created_at: r.get(4)?,
                    updated_at: r.get(5)?,
                })
            },
        )
        .map_err(|_| AppError::NotFound(format!("note {id}")))
}

pub fn list_notes(db: &Db, media_asset_id: &str) -> AppResult<Vec<MediaNote>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(
        "SELECT id, media_asset_id, t_s, text, created_at, updated_at FROM media_notes
         WHERE media_asset_id = ?1 AND deleted_at IS NULL ORDER BY t_s, created_at",
    )?;
    let rows = stmt.query_map([media_asset_id], |r| {
        Ok(MediaNote {
            id: r.get(0)?,
            media_asset_id: r.get(1)?,
            t_s: r.get(2)?,
            text: r.get(3)?,
            created_at: r.get(4)?,
            updated_at: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn clean_text(text: &str) -> AppResult<String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(AppError::Invalid("a note needs some text".into()));
    }
    if text.chars().count() > 4000 {
        return Err(AppError::Invalid(
            "notes are limited to 4000 characters".into(),
        ));
    }
    Ok(text.to_string())
}

pub fn add_note(db: &Db, media_asset_id: &str, t_s: f64, text: &str) -> AppResult<MediaNote> {
    let text = clean_text(text)?;
    if !t_s.is_finite() || t_s < 0.0 {
        return Err(AppError::Invalid("time out of range".into()));
    }
    media::get(db, media_asset_id)?;
    let id = new_id();
    let ts = now();
    db.lock().execute(
        "INSERT INTO media_notes (id, media_asset_id, t_s, text, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![id, media_asset_id, t_s, text, ts],
    )?;
    provenance::record(
        db,
        NewEvent {
            source_media_asset_id: Some(media_asset_id.into()),
            source_time_s: Some(t_s),
            ..NewEvent::user("MEDIA_NOTE", &id, "CREATED")
        },
    )?;
    get_note(db, &id)
}

/// Changes a note's text; the previous text is kept in provenance.
pub fn update_note(db: &Db, id: &str, text: &str) -> AppResult<MediaNote> {
    let text = clean_text(text)?;
    let before = get_note(db, id)?;
    if before.text == text {
        return Ok(before);
    }
    db.lock().execute(
        "UPDATE media_notes SET text = ?1, updated_at = ?2, version = version + 1 WHERE id = ?3",
        params![text, now(), id],
    )?;
    provenance::record(
        db,
        NewEvent::user("MEDIA_NOTE", id, "EDITED").details(json!({ "previous_text": before.text })),
    )?;
    get_note(db, id)
}

/// Hides a note (soft delete); its text stays in the database and provenance.
pub fn delete_note(db: &Db, id: &str) -> AppResult<()> {
    let before = get_note(db, id)?;
    db.lock().execute(
        "UPDATE media_notes SET deleted_at = ?1, updated_at = ?1, version = version + 1 WHERE id = ?2",
        params![now(), id],
    )?;
    provenance::record(
        db,
        NewEvent::user("MEDIA_NOTE", id, "DELETED").details(json!({ "text": before.text })),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::provenance::for_subject;

    fn seed(db: &Db) {
        db.lock().execute(
            "INSERT INTO media_assets (id, kind, file_name, file_size_bytes, original_path, imported_at, created_at, updated_at)
             VALUES ('m1', 'VIDEO', 'a.mp4', 1, '/a.mp4', 'x', 'x', 'x')",
            [],
        ).unwrap();
    }

    #[test]
    fn a_drawn_box_becomes_a_user_confirmed_encounter() {
        let db = Db::open_in_memory().unwrap();
        seed(&db);
        let tmp = tempfile::tempdir().unwrap();
        let enc = mark_frame(&db, tmp.path(), "m1", 4.2, [0.1, 0.2, 0.3, 0.4], " Turtle ").unwrap();
        assert_eq!(enc.category, "turtle");
        assert_eq!(enc.kind, "ANIMAL_SIGHTING");
        assert_eq!(enc.verification_state, "USER_CONFIRMED");
        assert_eq!((enc.start_s, enc.end_s), (4.2, 4.2));
        let track = repo::get_track(&db, enc.primary_track_id.as_deref().unwrap()).unwrap();
        assert_eq!(track.origin, "MANUAL");
        let geometry: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&track.geometry_path).unwrap()).unwrap();
        assert_eq!(geometry["frames"][0]["bbox"], json!([0.1, 0.2, 0.3, 0.4]));
        let events = for_subject(&db, "ENCOUNTER", &enc.id).unwrap();
        assert!(
            events
                .iter()
                .any(|e| e.event_type == "DRAWN" && e.actor_type == "USER")
        );
        assert!(mark_frame(&db, tmp.path(), "m1", 1.0, [0.9, 0.9, 0.3, 0.3], "fish").is_err());
        assert!(mark_frame(&db, tmp.path(), "m1", 1.0, [0.1, 0.1, 0.3, 0.3], "  ").is_err());
    }

    #[test]
    fn notes_keep_their_history() {
        let db = Db::open_in_memory().unwrap();
        seed(&db);
        let n = add_note(&db, "m1", 12.5, "  cleaning station  ").unwrap();
        assert_eq!(n.text, "cleaning station");
        add_note(&db, "m1", 3.0, "entry").unwrap();
        let edited = update_note(&db, &n.id, "cleaning station, two wrasse").unwrap();
        assert_eq!(edited.text, "cleaning station, two wrasse");
        let listed = list_notes(&db, "m1").unwrap();
        assert_eq!(
            listed.iter().map(|n| n.t_s).collect::<Vec<_>>(),
            vec![3.0, 12.5]
        );
        delete_note(&db, &n.id).unwrap();
        assert_eq!(list_notes(&db, "m1").unwrap().len(), 1);
        let events = for_subject(&db, "MEDIA_NOTE", &n.id).unwrap();
        let types: Vec<_> = events.iter().map(|e| e.event_type.as_str()).collect();
        assert!(
            types.contains(&"CREATED") && types.contains(&"EDITED") && types.contains(&"DELETED")
        );
        let edit = events.iter().find(|e| e.event_type == "EDITED").unwrap();
        assert_eq!(
            edit.details.as_ref().unwrap()["previous_text"],
            "cleaning station"
        );
        assert!(add_note(&db, "m1", 1.0, "   ").is_err());
    }

    #[test]
    fn categories_map_to_kinds() {
        assert_eq!(kind_for_category("Fish"), "ANIMAL_SIGHTING");
        assert_eq!(kind_for_category("branching coral"), "REEF_FEATURE");
        assert_eq!(kind_for_category("plastic debris"), "DEBRIS");
        assert_eq!(kind_for_category("diver"), "DIVER");
        assert_eq!(kind_for_category("anchor"), "OTHER");
    }
}
