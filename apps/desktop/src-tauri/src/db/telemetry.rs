use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::models::{json_value, json_vec};
use super::{Db, not_found, now};
use crate::error::AppResult;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TelemetryStreamRecord {
    pub id: String,
    pub dive_id: Option<String>,
    pub media_asset_id: Option<String>,
    pub source: String,
    pub format: Option<String>,
    pub device_make: Option<String>,
    pub device_model: Option<String>,
    pub file_name: Option<String>,
    pub sample_count: i64,
    pub started_at: Option<String>,
    pub duration_s: Option<f64>,
    pub max_depth_m: Option<f64>,
    pub avg_depth_m: Option<f64>,
    pub min_temp_c: Option<f64>,
    pub max_temp_c: Option<f64>,
    pub has_depth: bool,
    pub has_temperature: bool,
    pub has_gps: bool,
    pub surface_latitude: Option<f64>,
    pub surface_longitude: Option<f64>,
    pub samples_path: String,
    pub warnings: Vec<String>,
    pub summary: Option<Value>,
    pub created_at: String,
    pub updated_at: String,
    pub version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Alignment {
    pub media_asset_id: String,
    pub telemetry_stream_id: String,
    /// telemetry_t = video_t + offset_s
    pub offset_s: f64,
    /// AUTO_CLOCK | MANUAL | CAMERA
    pub method: String,
    pub updated_at: String,
}

const COLUMNS: &str = "id, dive_id, media_asset_id, source, format, device_make, device_model, file_name,
    sample_count, started_at, duration_s, max_depth_m, avg_depth_m, min_temp_c, max_temp_c, has_depth,
    has_temperature, has_gps, surface_latitude, surface_longitude, samples_path, warnings, summary_json,
    created_at, updated_at, version";

fn map(r: &Row<'_>) -> rusqlite::Result<TelemetryStreamRecord> {
    Ok(TelemetryStreamRecord {
        id: r.get(0)?,
        dive_id: r.get(1)?,
        media_asset_id: r.get(2)?,
        source: r.get(3)?,
        format: r.get(4)?,
        device_make: r.get(5)?,
        device_model: r.get(6)?,
        file_name: r.get(7)?,
        sample_count: r.get(8)?,
        started_at: r.get(9)?,
        duration_s: r.get(10)?,
        max_depth_m: r.get(11)?,
        avg_depth_m: r.get(12)?,
        min_temp_c: r.get(13)?,
        max_temp_c: r.get(14)?,
        has_depth: r.get::<_, i64>(15)? != 0,
        has_temperature: r.get::<_, i64>(16)? != 0,
        has_gps: r.get::<_, i64>(17)? != 0,
        surface_latitude: r.get(18)?,
        surface_longitude: r.get(19)?,
        samples_path: r.get(20)?,
        warnings: json_vec(r.get(21)?),
        summary: json_value(r.get(22)?),
        created_at: r.get(23)?,
        updated_at: r.get(24)?,
        version: r.get(25)?,
    })
}

pub fn insert(db: &Db, rec: &TelemetryStreamRecord) -> AppResult<TelemetryStreamRecord> {
    let ts = now();
    db.lock().execute(
        "INSERT INTO telemetry_streams (id, dive_id, media_asset_id, source, format, device_make, device_model,
            file_name, sample_count, started_at, duration_s, max_depth_m, avg_depth_m, min_temp_c, max_temp_c,
            has_depth, has_temperature, has_gps, surface_latitude, surface_longitude, samples_path, warnings,
            summary_json, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20,
            ?21, ?22, ?23, ?24, ?24)",
        params![
            rec.id,
            rec.dive_id,
            rec.media_asset_id,
            rec.source,
            rec.format,
            rec.device_make,
            rec.device_model,
            rec.file_name,
            rec.sample_count,
            rec.started_at,
            rec.duration_s,
            rec.max_depth_m,
            rec.avg_depth_m,
            rec.min_temp_c,
            rec.max_temp_c,
            rec.has_depth as i64,
            rec.has_temperature as i64,
            rec.has_gps as i64,
            rec.surface_latitude,
            rec.surface_longitude,
            rec.samples_path,
            serde_json::to_string(&rec.warnings)?,
            rec.summary.as_ref().map(|v| v.to_string()),
            ts
        ],
    )?;
    get(db, &rec.id)
}

pub fn get(db: &Db, id: &str) -> AppResult<TelemetryStreamRecord> {
    db.lock()
        .query_row(
            &format!(
                "SELECT {COLUMNS} FROM telemetry_streams WHERE id = ?1 AND deleted_at IS NULL"
            ),
            [id],
            map,
        )
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => not_found("telemetry stream", id),
            other => other.into(),
        })
}

pub fn list_for_dive(db: &Db, dive_id: &str) -> AppResult<Vec<TelemetryStreamRecord>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM telemetry_streams WHERE dive_id = ?1 AND deleted_at IS NULL ORDER BY created_at"
    ))?;
    let rows = stmt.query_map([dive_id], map)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn list_for_media(db: &Db, media_asset_id: &str) -> AppResult<Vec<TelemetryStreamRecord>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM telemetry_streams WHERE media_asset_id = ?1 AND deleted_at IS NULL ORDER BY created_at"
    ))?;
    let rows = stmt.query_map([media_asset_id], map)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn find_for_media(
    db: &Db,
    media_asset_id: &str,
    source: &str,
) -> AppResult<Option<TelemetryStreamRecord>> {
    Ok(db
        .lock()
        .query_row(
            &format!(
                "SELECT {COLUMNS} FROM telemetry_streams WHERE media_asset_id = ?1 AND source = ?2
                 AND deleted_at IS NULL ORDER BY created_at DESC LIMIT 1"
            ),
            params![media_asset_id, source],
            map,
        )
        .optional()?)
}

pub fn set_dive(db: &Db, id: &str, dive_id: Option<&str>) -> AppResult<()> {
    db.lock().execute(
        "UPDATE telemetry_streams SET dive_id = ?1, updated_at = ?2, version = version + 1 WHERE id = ?3",
        params![dive_id, now(), id],
    )?;
    Ok(())
}

pub fn remove(db: &Db, id: &str) -> AppResult<()> {
    let changed = db.lock().execute(
        "UPDATE telemetry_streams SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2 AND deleted_at IS NULL",
        params![now(), id],
    )?;
    if changed == 0 {
        return Err(not_found("telemetry stream", id));
    }
    db.lock().execute(
        "DELETE FROM media_telemetry_alignments WHERE telemetry_stream_id = ?1",
        [id],
    )?;
    Ok(())
}

pub fn upsert_alignment(
    db: &Db,
    media_asset_id: &str,
    stream_id: &str,
    offset_s: f64,
    method: &str,
) -> AppResult<Alignment> {
    let ts = now();
    db.lock().execute(
        "INSERT INTO media_telemetry_alignments (media_asset_id, telemetry_stream_id, offset_s, method, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)
         ON CONFLICT(media_asset_id, telemetry_stream_id) DO UPDATE SET offset_s = excluded.offset_s,
            method = excluded.method, updated_at = excluded.updated_at",
        params![media_asset_id, stream_id, offset_s, method, ts],
    )?;
    Ok(Alignment {
        media_asset_id: media_asset_id.into(),
        telemetry_stream_id: stream_id.into(),
        offset_s,
        method: method.into(),
        updated_at: ts,
    })
}

pub fn alignments_for_media(db: &Db, media_asset_id: &str) -> AppResult<Vec<Alignment>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(
        "SELECT a.media_asset_id, a.telemetry_stream_id, a.offset_s, a.method, a.updated_at
         FROM media_telemetry_alignments a
         JOIN telemetry_streams s ON s.id = a.telemetry_stream_id AND s.deleted_at IS NULL
         WHERE a.media_asset_id = ?1 ORDER BY a.created_at",
    )?;
    let rows = stmt.query_map([media_asset_id], |r| {
        Ok(Alignment {
            media_asset_id: r.get(0)?,
            telemetry_stream_id: r.get(1)?,
            offset_s: r.get(2)?,
            method: r.get(3)?,
            updated_at: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn alignment(db: &Db, media_asset_id: &str, stream_id: &str) -> AppResult<Option<Alignment>> {
    Ok(db
        .lock()
        .query_row(
            "SELECT media_asset_id, telemetry_stream_id, offset_s, method, updated_at
             FROM media_telemetry_alignments WHERE media_asset_id = ?1 AND telemetry_stream_id = ?2",
            params![media_asset_id, stream_id],
            |r| {
                Ok(Alignment {
                    media_asset_id: r.get(0)?,
                    telemetry_stream_id: r.get(1)?,
                    offset_s: r.get(2)?,
                    method: r.get(3)?,
                    updated_at: r.get(4)?,
                })
            },
        )
        .optional()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(id: &str) -> TelemetryStreamRecord {
        TelemetryStreamRecord {
            id: id.into(),
            dive_id: Some("d1".into()),
            media_asset_id: None,
            source: "CSV".into(),
            format: Some("CSV".into()),
            device_make: None,
            device_model: None,
            file_name: Some("dive.csv".into()),
            sample_count: 3,
            started_at: None,
            duration_s: Some(60.0),
            max_depth_m: Some(12.0),
            avg_depth_m: Some(6.0),
            min_temp_c: Some(28.0),
            max_temp_c: Some(29.0),
            has_depth: true,
            has_temperature: true,
            has_gps: false,
            surface_latitude: None,
            surface_longitude: None,
            samples_path: "/tmp/x.json".into(),
            warnings: vec!["assumed metres".into()],
            summary: None,
            created_at: String::new(),
            updated_at: String::new(),
            version: 1,
        }
    }

    #[test]
    fn stream_and_alignment_round_trip() {
        let db = Db::open_in_memory().unwrap();
        db.lock()
            .execute(
                "INSERT INTO dives (id, created_at, updated_at) VALUES ('d1', 'x', 'x')",
                [],
            )
            .unwrap();
        db.lock().execute(
            "INSERT INTO media_assets (id, kind, file_name, file_size_bytes, original_path, imported_at, created_at, updated_at)
             VALUES ('m1', 'VIDEO', 'a.mp4', 1, '/a.mp4', 'x', 'x', 'x')",
            [],
        ).unwrap();
        let s = insert(&db, &rec("t1")).unwrap();
        assert_eq!(s.warnings, vec!["assumed metres"]);
        assert!(s.has_depth && !s.has_gps);
        assert_eq!(list_for_dive(&db, "d1").unwrap().len(), 1);

        let a = upsert_alignment(&db, "m1", "t1", 15.0, "AUTO_CLOCK").unwrap();
        assert_eq!(a.offset_s, 15.0);
        let a = upsert_alignment(&db, "m1", "t1", 17.5, "MANUAL").unwrap();
        assert_eq!(a.method, "MANUAL");
        assert_eq!(alignments_for_media(&db, "m1").unwrap().len(), 1);
        assert_eq!(alignment(&db, "m1", "t1").unwrap().unwrap().offset_s, 17.5);

        remove(&db, "t1").unwrap();
        assert!(get(&db, "t1").is_err());
        assert!(alignments_for_media(&db, "m1").unwrap().is_empty());
    }
}
