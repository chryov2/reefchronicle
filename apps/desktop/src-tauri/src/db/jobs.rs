use rusqlite::{Row, params};
use serde_json::Value;

use super::models::{Job, json_value};
use super::{Db, new_id, not_found, now};
use crate::error::AppResult;

const COLUMNS: &str =
    "id, kind, subject_type, subject_id, status, stage, progress, message, params, result,
    error, attempts, created_at, started_at, finished_at, updated_at";

fn map(r: &Row<'_>) -> rusqlite::Result<Job> {
    Ok(Job {
        id: r.get(0)?,
        kind: r.get(1)?,
        subject_type: r.get(2)?,
        subject_id: r.get(3)?,
        status: r.get(4)?,
        stage: r.get(5)?,
        progress: r.get(6)?,
        message: r.get(7)?,
        params: json_value(r.get(8)?).unwrap_or(Value::Object(Default::default())),
        result: json_value(r.get(9)?),
        error: r.get(10)?,
        attempts: r.get(11)?,
        created_at: r.get(12)?,
        started_at: r.get(13)?,
        finished_at: r.get(14)?,
        updated_at: r.get(15)?,
    })
}

pub fn create(
    db: &Db,
    kind: &str,
    subject_type: Option<&str>,
    subject_id: Option<&str>,
    params: &Value,
) -> AppResult<Job> {
    create_with_id(db, &new_id(), kind, subject_type, subject_id, params)
}

pub fn create_with_id(
    db: &Db,
    id: &str,
    kind: &str,
    subject_type: Option<&str>,
    subject_id: Option<&str>,
    params: &Value,
) -> AppResult<Job> {
    let ts = now();
    {
        let conn = db.lock();
        conn.execute(
            "INSERT INTO jobs (id, kind, subject_type, subject_id, status, progress, params, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 'QUEUED', 0, ?5, ?6, ?6)",
            params![id, kind, subject_type, subject_id, serde_json::to_string(params)?, ts],
        )?;
    }
    get(db, id)
}

pub fn get(db: &Db, id: &str) -> AppResult<Job> {
    let conn = db.lock();
    conn.query_row(
        &format!("SELECT {COLUMNS} FROM jobs WHERE id = ?1"),
        [id],
        map,
    )
    .map_err(|e| match e {
        rusqlite::Error::QueryReturnedNoRows => not_found("job", id),
        other => other.into(),
    })
}

pub fn list(db: &Db, limit: i64) -> AppResult<Vec<Job>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM jobs ORDER BY created_at DESC LIMIT ?1"
    ))?;
    let rows = stmt.query_map([limit], map)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn list_for_subject(db: &Db, subject_type: &str, subject_id: &str) -> AppResult<Vec<Job>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM jobs WHERE subject_type = ?1 AND subject_id = ?2 ORDER BY created_at DESC"
    ))?;
    let rows = stmt.query_map(params![subject_type, subject_id], map)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Jobs that were queued or running when the app last exited.
pub fn unfinished(db: &Db) -> AppResult<Vec<Job>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM jobs WHERE status IN ('QUEUED', 'RUNNING') ORDER BY created_at"
    ))?;
    let rows = stmt.query_map([], map)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn mark_started(db: &Db, id: &str) -> AppResult<Job> {
    let ts = now();
    db.lock().execute(
        "UPDATE jobs SET status = 'RUNNING', started_at = COALESCE(started_at, ?1), finished_at = NULL,
            error = NULL, attempts = attempts + 1, updated_at = ?1 WHERE id = ?2",
        params![ts, id],
    )?;
    get(db, id)
}

pub fn set_progress(
    db: &Db,
    id: &str,
    stage: Option<&str>,
    progress: f64,
    message: Option<&str>,
) -> AppResult<Job> {
    db.lock().execute(
        "UPDATE jobs SET stage = COALESCE(?1, stage), progress = ?2, message = COALESCE(?3, message),
            updated_at = ?4 WHERE id = ?5",
        params![stage, progress.clamp(0.0, 1.0), message, now(), id],
    )?;
    get(db, id)
}

pub fn finish(
    db: &Db,
    id: &str,
    status: &str,
    result: Option<&Value>,
    error: Option<&str>,
) -> AppResult<Job> {
    let ts = now();
    db.lock().execute(
        "UPDATE jobs SET status = ?1, result = ?2, error = ?3, finished_at = ?4, updated_at = ?4,
            progress = CASE WHEN ?1 = 'SUCCEEDED' THEN 1.0 ELSE progress END WHERE id = ?5",
        params![
            status,
            result.map(serde_json::to_string).transpose()?,
            error,
            ts,
            id
        ],
    )?;
    get(db, id)
}

/// Put a terminal job back in the queue (retry).
pub fn requeue(db: &Db, id: &str) -> AppResult<Job> {
    db.lock().execute(
        "UPDATE jobs SET status = 'QUEUED', progress = 0, error = NULL, finished_at = NULL, updated_at = ?1
         WHERE id = ?2",
        params![now(), id],
    )?;
    get(db, id)
}

pub fn clear_finished(db: &Db) -> AppResult<usize> {
    Ok(db.lock().execute(
        "DELETE FROM jobs WHERE status IN ('SUCCEEDED', 'FAILED', 'CANCELLED')",
        [],
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn lifecycle() {
        let db = Db::open_in_memory().unwrap();
        let j = create(
            &db,
            "media_ingest",
            Some("MEDIA"),
            Some("m1"),
            &json!({"x": 1}),
        )
        .unwrap();
        assert_eq!(j.status, "QUEUED");
        assert_eq!(unfinished(&db).unwrap().len(), 1);
        let j = mark_started(&db, &j.id).unwrap();
        assert_eq!((j.status.as_str(), j.attempts), ("RUNNING", 1));
        let j = set_progress(&db, &j.id, Some("hash"), 1.7, Some("hashing")).unwrap();
        assert_eq!(j.progress, 1.0);
        let j = finish(&db, &j.id, "FAILED", None, Some("boom")).unwrap();
        assert!(j.is_terminal());
        assert!(unfinished(&db).unwrap().is_empty());
        let j = requeue(&db, &j.id).unwrap();
        assert_eq!(j.status, "QUEUED");
        let j = mark_started(&db, &j.id).unwrap();
        assert_eq!(j.attempts, 2);
        let j = finish(&db, &j.id, "SUCCEEDED", Some(&json!({"ok": true})), None).unwrap();
        assert_eq!(j.progress, 1.0);
        assert_eq!(list_for_subject(&db, "MEDIA", "m1").unwrap().len(), 1);
        assert_eq!(clear_finished(&db).unwrap(), 1);
    }
}
