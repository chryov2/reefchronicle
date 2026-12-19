use rusqlite::{OptionalExtension, Row, params};

use super::models::MediaAsset;
use super::{Db, not_found, now};
use crate::error::AppResult;

const COLUMNS: &str = "id, owner_user_id, dive_id, kind, sha256, file_name, file_size_bytes, container,
    video_codec, audio_codec, width, height, fps_num, fps_den, duration_s, recorded_at, camera_make,
    camera_model, has_gpmf, gps_latitude, gps_longitude, source, source_ref, visibility, share_thumbnail,
    share_clips, original_path, file_status, import_status, duplicate_of, thumbnail_path, filmstrip_path,
    proxy_path, proxy_status, imported_at, created_at, updated_at, version";

fn map(r: &Row<'_>) -> rusqlite::Result<MediaAsset> {
    Ok(MediaAsset {
        id: r.get(0)?,
        owner_user_id: r.get(1)?,
        dive_id: r.get(2)?,
        kind: r.get(3)?,
        sha256: r.get(4)?,
        file_name: r.get(5)?,
        file_size_bytes: r.get(6)?,
        container: r.get(7)?,
        video_codec: r.get(8)?,
        audio_codec: r.get(9)?,
        width: r.get(10)?,
        height: r.get(11)?,
        fps_num: r.get(12)?,
        fps_den: r.get(13)?,
        duration_s: r.get(14)?,
        recorded_at: r.get(15)?,
        camera_make: r.get(16)?,
        camera_model: r.get(17)?,
        has_gpmf: r.get::<_, i64>(18)? != 0,
        gps_latitude: r.get(19)?,
        gps_longitude: r.get(20)?,
        source: r.get(21)?,
        source_ref: r.get(22)?,
        visibility: r.get(23)?,
        share_thumbnail: r.get::<_, i64>(24)? != 0,
        share_clips: r.get::<_, i64>(25)? != 0,
        original_path: r.get(26)?,
        file_status: r.get(27)?,
        import_status: r.get(28)?,
        duplicate_of: r.get(29)?,
        thumbnail_path: r.get(30)?,
        filmstrip_path: r.get(31)?,
        proxy_path: r.get(32)?,
        proxy_status: r.get(33)?,
        imported_at: r.get(34)?,
        created_at: r.get(35)?,
        updated_at: r.get(36)?,
        version: r.get(37)?,
    })
}

/// Everything known about a file at import time (from ffprobe). Hash arrives later.
#[derive(Debug, Clone, Default)]
pub struct NewMediaAsset {
    pub dive_id: Option<String>,
    pub kind: String,
    pub file_name: String,
    pub file_size_bytes: i64,
    pub container: Option<String>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub fps_num: Option<i64>,
    pub fps_den: Option<i64>,
    pub duration_s: Option<f64>,
    pub recorded_at: Option<String>,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub has_gpmf: bool,
    pub gps_latitude: Option<f64>,
    pub gps_longitude: Option<f64>,
    pub source: String,
    pub source_ref: Option<String>,
    pub original_path: String,
    pub probe_json: Option<String>,
}

pub fn insert(db: &Db, id: &str, a: &NewMediaAsset) -> AppResult<MediaAsset> {
    let ts = now();
    {
        let conn = db.lock();
        conn.execute(
            "INSERT INTO media_assets (id, dive_id, kind, file_name, file_size_bytes, container, video_codec,
                audio_codec, width, height, fps_num, fps_den, duration_s, recorded_at, camera_make, camera_model,
                has_gpmf, gps_latitude, gps_longitude, source, source_ref, original_path, probe_json,
                import_status, imported_at, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19,
                ?20, ?21, ?22, ?23, 'IMPORTING', ?24, ?24, ?24)",
            params![
                id,
                a.dive_id,
                a.kind,
                a.file_name,
                a.file_size_bytes,
                a.container,
                a.video_codec,
                a.audio_codec,
                a.width,
                a.height,
                a.fps_num,
                a.fps_den,
                a.duration_s,
                a.recorded_at,
                a.camera_make,
                a.camera_model,
                a.has_gpmf as i64,
                a.gps_latitude,
                a.gps_longitude,
                a.source,
                a.source_ref,
                a.original_path,
                a.probe_json,
                ts
            ],
        )?;
    }
    get(db, id)
}

pub fn get(db: &Db, id: &str) -> AppResult<MediaAsset> {
    let conn = db.lock();
    conn.query_row(
        &format!("SELECT {COLUMNS} FROM media_assets WHERE id = ?1 AND deleted_at IS NULL"),
        [id],
        map,
    )
    .map_err(|e| match e {
        rusqlite::Error::QueryReturnedNoRows => not_found("media asset", id),
        other => other.into(),
    })
}

pub fn list(db: &Db, dive_id: Option<&str>) -> AppResult<Vec<MediaAsset>> {
    let conn = db.lock();
    let sql = match dive_id {
        Some(_) => format!(
            "SELECT {COLUMNS} FROM media_assets WHERE deleted_at IS NULL AND dive_id = ?1
             ORDER BY COALESCE(recorded_at, imported_at), file_name"
        ),
        None => format!(
            "SELECT {COLUMNS} FROM media_assets WHERE deleted_at IS NULL
             ORDER BY imported_at DESC"
        ),
    };
    let mut stmt = conn.prepare(&sql)?;
    let rows = match dive_id {
        Some(d) => stmt.query_map([d], map)?,
        None => stmt.query_map([], map)?,
    };
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn find_by_path(db: &Db, path: &str) -> AppResult<Option<MediaAsset>> {
    let conn = db.lock();
    Ok(conn
        .query_row(
            &format!(
                "SELECT {COLUMNS} FROM media_assets WHERE original_path = ?1 AND deleted_at IS NULL"
            ),
            [path],
            map,
        )
        .optional()?)
}

/// Another non-deleted asset with the same content hash, if any.
pub fn find_duplicate(db: &Db, sha256: &str, except_id: &str) -> AppResult<Option<MediaAsset>> {
    let conn = db.lock();
    Ok(conn
        .query_row(
            &format!(
                "SELECT {COLUMNS} FROM media_assets
                 WHERE sha256 = ?1 AND id != ?2 AND deleted_at IS NULL AND import_status != 'DUPLICATE'
                 ORDER BY imported_at LIMIT 1"
            ),
            params![sha256, except_id],
            map,
        )
        .optional()?)
}

pub fn set_hash(db: &Db, id: &str, sha256: &str) -> AppResult<()> {
    let conn = db.lock();
    conn.execute(
        "UPDATE media_assets SET sha256 = ?1, updated_at = ?2 WHERE id = ?3",
        params![sha256, now(), id],
    )?;
    Ok(())
}

pub fn set_import_status(
    db: &Db,
    id: &str,
    status: &str,
    duplicate_of: Option<&str>,
) -> AppResult<()> {
    let conn = db.lock();
    conn.execute(
        "UPDATE media_assets SET import_status = ?1, duplicate_of = ?2, updated_at = ?3 WHERE id = ?4",
        params![status, duplicate_of, now(), id],
    )?;
    Ok(())
}

pub fn set_derived(
    db: &Db,
    id: &str,
    thumbnail: Option<&str>,
    filmstrip: Option<&str>,
) -> AppResult<()> {
    let conn = db.lock();
    conn.execute(
        "UPDATE media_assets SET thumbnail_path = COALESCE(?1, thumbnail_path),
            filmstrip_path = COALESCE(?2, filmstrip_path), updated_at = ?3 WHERE id = ?4",
        params![thumbnail, filmstrip, now(), id],
    )?;
    Ok(())
}

pub fn set_proxy(db: &Db, id: &str, status: &str, path: Option<&str>) -> AppResult<()> {
    let conn = db.lock();
    conn.execute(
        "UPDATE media_assets SET proxy_status = ?1, proxy_path = COALESCE(?2, proxy_path),
            updated_at = ?3 WHERE id = ?4",
        params![status, path, now(), id],
    )?;
    Ok(())
}

pub fn set_file_status(db: &Db, id: &str, status: &str) -> AppResult<()> {
    let conn = db.lock();
    conn.execute(
        "UPDATE media_assets SET file_status = ?1, updated_at = ?2 WHERE id = ?3",
        params![status, now(), id],
    )?;
    Ok(())
}

pub fn relink(db: &Db, id: &str, new_path: &str, file_size_bytes: i64) -> AppResult<()> {
    let conn = db.lock();
    conn.execute(
        "UPDATE media_assets SET original_path = ?1, file_size_bytes = ?2, file_status = 'OK',
            updated_at = ?3, version = version + 1 WHERE id = ?4",
        params![new_path, file_size_bytes, now(), id],
    )?;
    Ok(())
}

pub fn assign_dive(db: &Db, id: &str, dive_id: Option<&str>) -> AppResult<()> {
    let conn = db.lock();
    let changed = conn.execute(
        "UPDATE media_assets SET dive_id = ?1, updated_at = ?2, version = version + 1
         WHERE id = ?3 AND deleted_at IS NULL",
        params![dive_id, now(), id],
    )?;
    if changed == 0 {
        return Err(not_found("media asset", id));
    }
    Ok(())
}

pub fn set_sharing(
    db: &Db,
    id: &str,
    visibility: Option<&str>,
    share_thumbnail: Option<bool>,
    share_clips: Option<bool>,
) -> AppResult<()> {
    let conn = db.lock();
    conn.execute(
        "UPDATE media_assets SET visibility = COALESCE(?1, visibility),
            share_thumbnail = COALESCE(?2, share_thumbnail), share_clips = COALESCE(?3, share_clips),
            updated_at = ?4, version = version + 1 WHERE id = ?5",
        params![
            visibility,
            share_thumbnail.map(|b| b as i64),
            share_clips.map(|b| b as i64),
            now(),
            id
        ],
    )?;
    Ok(())
}

/// Soft delete of the record only. The original file on disk is never touched.
pub fn remove(db: &Db, id: &str) -> AppResult<()> {
    let conn = db.lock();
    let changed = conn.execute(
        "UPDATE media_assets SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2 AND deleted_at IS NULL",
        params![now(), id],
    )?;
    if changed == 0 {
        return Err(not_found("media asset", id));
    }
    Ok(())
}

pub fn probe_json(db: &Db, id: &str) -> AppResult<Option<String>> {
    let conn = db.lock();
    Ok(conn
        .query_row(
            "SELECT probe_json FROM media_assets WHERE id = ?1",
            [id],
            |r| r.get(0),
        )
        .optional()?
        .flatten())
}

pub fn all_paths(db: &Db) -> AppResult<Vec<(String, String)>> {
    let conn = db.lock();
    let mut stmt =
        conn.prepare("SELECT id, original_path FROM media_assets WHERE deleted_at IS NULL")?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(path: &str) -> NewMediaAsset {
        NewMediaAsset {
            kind: "VIDEO".into(),
            file_name: "GX010001.MP4".into(),
            file_size_bytes: 1234,
            source: "LOCAL_FILE".into(),
            original_path: path.into(),
            ..Default::default()
        }
    }

    #[test]
    fn duplicate_detection_by_hash() {
        let db = Db::open_in_memory().unwrap();
        let a = insert(&db, "a", &sample("/v/a.mp4")).unwrap();
        assert_eq!(a.import_status, "IMPORTING");
        set_hash(&db, "a", "deadbeef").unwrap();
        set_import_status(&db, "a", "READY", None).unwrap();

        insert(&db, "b", &sample("/v/b.mp4")).unwrap();
        set_hash(&db, "b", "deadbeef").unwrap();
        let dup = find_duplicate(&db, "deadbeef", "b").unwrap().unwrap();
        assert_eq!(dup.id, "a");
        set_import_status(&db, "b", "DUPLICATE", Some("a")).unwrap();
        let b = get(&db, "b").unwrap();
        assert_eq!(b.duplicate_of.as_deref(), Some("a"));
        // A duplicate record is never itself reported as the canonical copy.
        insert(&db, "c", &sample("/v/c.mp4")).unwrap();
        set_hash(&db, "c", "deadbeef").unwrap();
        assert_eq!(
            find_duplicate(&db, "deadbeef", "c").unwrap().unwrap().id,
            "a"
        );
        assert!(find_by_path(&db, "/v/a.mp4").unwrap().is_some());
        assert!(find_by_path(&db, "/v/zzz.mp4").unwrap().is_none());
    }

    #[test]
    fn relink_and_remove_keep_history() {
        let db = Db::open_in_memory().unwrap();
        insert(&db, "a", &sample("/old/a.mp4")).unwrap();
        set_file_status(&db, "a", "MISSING").unwrap();
        assert_eq!(get(&db, "a").unwrap().file_status, "MISSING");
        relink(&db, "a", "/new/a.mp4", 999).unwrap();
        let a = get(&db, "a").unwrap();
        assert_eq!(a.file_status, "OK");
        assert_eq!(a.original_path, "/new/a.mp4");
        assert_eq!(a.version, 2);
        remove(&db, "a").unwrap();
        assert!(get(&db, "a").is_err());
        assert!(list(&db, None).unwrap().is_empty());
    }
}
