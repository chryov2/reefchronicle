//! Telemetry service: imports dive-computer files, extracts GoPro GPMF from videos, aligns
//! streams with videos and fills dive-log fields with provenance. Parsing lives in the
//! `dive-telemetry` crate; this module only persists and connects things.

use std::path::Path;

use dive_telemetry::{
    AlignedTelemetry, DiveSummary, TelemetrySample, TelemetryStream, detect_format,
    estimate_offset, extract_gpmf_from_mp4, parse_any, parse_gpmf,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::db::models::DivePatch;
use crate::db::provenance::{self, NewEvent};
use crate::db::telemetry::{self as repo, Alignment, TelemetryStreamRecord};
use crate::db::{Db, dives, media, new_id};
use crate::error::{AppError, AppResult};
use crate::media::ffmpeg::Ffmpeg;
use crate::paths::LibraryPaths;

/// Outcome of importing a stream into a dive.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportResult {
    pub stream: TelemetryStreamRecord,
    /// Dive-log fields filled from this stream (empty fields only unless `overwrite`).
    pub applied_fields: Vec<String>,
    /// Fields that already had a value and were left alone.
    pub skipped_fields: Vec<String>,
    /// Videos of the dive that received an automatic clock-based alignment.
    pub aligned_media: Vec<Alignment>,
    /// Videos that could not be aligned automatically (no recording timestamp).
    pub unaligned_media: Vec<String>,
}

/// Samples re-timed to a video's clock, for charts and the live readout.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoProfile {
    pub stream_id: String,
    pub source: String,
    pub offset_s: f64,
    pub method: String,
    pub samples: Vec<TelemetrySample>,
    pub covered_range: Option<(f64, f64)>,
}

pub fn samples_path(paths: &LibraryPaths, stream_id: &str) -> std::path::PathBuf {
    paths.telemetry_dir().join(format!("{stream_id}.json"))
}

fn record_from_stream(
    id: &str,
    stream: &TelemetryStream,
    dive_id: Option<&str>,
    media_asset_id: Option<&str>,
    format: Option<&str>,
    file_name: Option<&str>,
    samples_path: &Path,
) -> TelemetryStreamRecord {
    let summary = DiveSummary::from_stream(stream);
    let (min_t, max_t) = stream
        .temperature_range()
        .map(|(a, b)| (Some(a), Some(b)))
        .unwrap_or((None, None));
    let (lat, lon) = stream
        .surface_position()
        .map(|(a, b)| (Some(a), Some(b)))
        .unwrap_or((None, None));
    TelemetryStreamRecord {
        id: id.into(),
        dive_id: dive_id.map(str::to_string),
        media_asset_id: media_asset_id.map(str::to_string),
        source: stream.source.as_str().into(),
        format: format.map(str::to_string),
        device_make: stream.device_make.clone(),
        device_model: stream.device_model.clone(),
        file_name: file_name.map(str::to_string),
        sample_count: stream.samples.len() as i64,
        started_at: stream
            .started_at
            .map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)),
        duration_s: stream.duration_s(),
        max_depth_m: stream.max_depth_m(),
        avg_depth_m: stream.avg_depth_m(),
        min_temp_c: min_t,
        max_temp_c: max_t,
        has_depth: stream.samples.iter().any(|s| s.depth_m.is_some()),
        has_temperature: stream.samples.iter().any(|s| s.temp_c.is_some()),
        has_gps: stream
            .samples
            .iter()
            .any(|s| s.lat.is_some() && s.lon.is_some()),
        surface_latitude: lat,
        surface_longitude: lon,
        samples_path: samples_path.to_string_lossy().into(),
        warnings: stream.warnings.clone(),
        summary: serde_json::to_value(&summary).ok(),
        created_at: String::new(),
        updated_at: String::new(),
        version: 1,
    }
}

fn persist(
    db: &Db,
    paths: &LibraryPaths,
    stream: &TelemetryStream,
    dive_id: Option<&str>,
    media_asset_id: Option<&str>,
    format: Option<&str>,
    file_name: Option<&str>,
) -> AppResult<TelemetryStreamRecord> {
    let id = new_id();
    let path = samples_path(paths, &id);
    std::fs::create_dir_all(paths.telemetry_dir())?;
    std::fs::write(&path, serde_json::to_vec(stream)?)?;
    let rec = record_from_stream(
        &id,
        stream,
        dive_id,
        media_asset_id,
        format,
        file_name,
        &path,
    );
    let saved = repo::insert(db, &rec)?;
    provenance::record(
        db,
        NewEvent::user("TELEMETRY", &id, "IMPORTED").details(json!({
            "source": saved.source, "file_name": file_name, "sample_count": saved.sample_count,
            "warnings": saved.warnings, "media_asset_id": media_asset_id,
        })),
    )?;
    Ok(saved)
}

pub fn load_stream(rec: &TelemetryStreamRecord) -> AppResult<TelemetryStream> {
    let bytes = std::fs::read(&rec.samples_path).map_err(|e| {
        AppError::NotFound(format!(
            "telemetry samples missing ({}): {e}",
            rec.samples_path
        ))
    })?;
    Ok(serde_json::from_slice(&bytes)?)
}

/// Imports a FIT/UDDF/CSV file into a dive.
pub fn import_file(
    db: &Db,
    paths: &LibraryPaths,
    dive_id: &str,
    file: &Path,
    overwrite: bool,
) -> AppResult<ImportResult> {
    dives::get(db, dive_id)?;
    let bytes = std::fs::read(file)
        .map_err(|e| AppError::Invalid(format!("cannot read {}: {e}", file.display())))?;
    let file_name = file
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let format = detect_format(&bytes, &file_name).map(|f| format!("{f:?}").to_uppercase());
    let stream = parse_any(&bytes, &file_name).map_err(|e| AppError::Invalid(e.to_string()))?;
    let rec = persist(
        db,
        paths,
        &stream,
        Some(dive_id),
        None,
        format.as_deref(),
        Some(&file_name),
    )?;
    finish_import(db, dive_id, &rec, &stream, overwrite)
}

/// Extracts the GoPro GPMF stream from a video asset (no-op when the file has none).
pub async fn extract_from_asset(
    db: &Db,
    paths: &LibraryPaths,
    ffmpeg: &Ffmpeg,
    asset_id: &str,
) -> AppResult<Option<ImportResult>> {
    let asset = media::get(db, asset_id)?;
    if let Some(existing) = repo::find_for_media(db, asset_id, "GPMF")? {
        let stream = load_stream(&existing)?;
        return Ok(Some(apply_camera_stream(
            db, &asset, &existing, &stream, false,
        )?));
    }
    let ffmpeg_path = ffmpeg.ffmpeg.clone();
    let video = std::path::PathBuf::from(&asset.original_path);
    let raw = tokio::task::spawn_blocking(move || extract_gpmf_from_mp4(&ffmpeg_path, &video))
        .await
        .map_err(|e| AppError::internal(format!("gpmf task: {e}")))?
        .map_err(|e| AppError::Ffmpeg(format!("GPMF extraction failed: {e}")))?;
    let Some(raw) = raw else {
        return Ok(None);
    };
    let mut stream = match parse_gpmf(&raw) {
        Ok(s) => s,
        Err(dive_telemetry::TelemetryError::Empty) => return Ok(None),
        Err(e) => return Err(AppError::Invalid(format!("GPMF: {e}"))),
    };
    // The camera clock is the video clock; anchor the stream to the recording time when known.
    if stream.started_at.is_none()
        && let Some(rec) = &asset.recorded_at
        && let Ok(t) = chrono::DateTime::parse_from_rfc3339(rec)
    {
        stream.started_at = Some(t.with_timezone(&chrono::Utc));
    }
    let rec = persist(
        db,
        paths,
        &stream,
        asset.dive_id.as_deref(),
        Some(asset_id),
        Some("GPMF"),
        Some(&asset.file_name),
    )?;
    Ok(Some(apply_camera_stream(db, &asset, &rec, &stream, false)?))
}

fn apply_camera_stream(
    db: &Db,
    asset: &crate::db::models::MediaAsset,
    rec: &TelemetryStreamRecord,
    stream: &TelemetryStream,
    overwrite: bool,
) -> AppResult<ImportResult> {
    // Camera telemetry shares the video's own clock: offset 0.
    let alignment = repo::upsert_alignment(db, &asset.id, &rec.id, 0.0, "CAMERA")?;
    let (applied, skipped) = match &asset.dive_id {
        Some(dive_id) => apply_summary(db, dive_id, rec, stream, overwrite)?,
        None => (vec![], vec![]),
    };
    Ok(ImportResult {
        stream: rec.clone(),
        applied_fields: applied,
        skipped_fields: skipped,
        aligned_media: vec![alignment],
        unaligned_media: vec![],
    })
}

fn finish_import(
    db: &Db,
    dive_id: &str,
    rec: &TelemetryStreamRecord,
    stream: &TelemetryStream,
    overwrite: bool,
) -> AppResult<ImportResult> {
    let (applied, skipped) = apply_summary(db, dive_id, rec, stream, overwrite)?;
    let mut aligned = Vec::new();
    let mut unaligned = Vec::new();
    for asset in media::list(db, Some(dive_id))? {
        if asset.kind != "VIDEO" {
            continue;
        }
        if repo::alignment(db, &asset.id, &rec.id)?.is_some() {
            continue;
        }
        let recorded = asset
            .recorded_at
            .as_deref()
            .and_then(|r| chrono::DateTime::parse_from_rfc3339(r).ok())
            .map(|t| t.with_timezone(&chrono::Utc));
        match estimate_offset(recorded, stream) {
            Some(offset) => aligned.push(repo::upsert_alignment(
                db,
                &asset.id,
                &rec.id,
                offset,
                "AUTO_CLOCK",
            )?),
            None => unaligned.push(asset.id.clone()),
        }
    }
    Ok(ImportResult {
        stream: rec.clone(),
        applied_fields: applied,
        skipped_fields: skipped,
        aligned_media: aligned,
        unaligned_media: unaligned,
    })
}

/// Fills dive-log fields from the stream summary. Existing values are kept unless `overwrite`.
/// Every written field records the telemetry source as provenance.
pub fn apply_summary(
    db: &Db,
    dive_id: &str,
    rec: &TelemetryStreamRecord,
    stream: &TelemetryStream,
    overwrite: bool,
) -> AppResult<(Vec<String>, Vec<String>)> {
    let dive = dives::get(db, dive_id)?;
    let summary = DiveSummary::from_stream(stream);
    let mut patch = DivePatch {
        source: Some(rec.source.clone()),
        source_ref: rec.file_name.clone(),
        ..Default::default()
    };
    let mut applied = Vec::new();
    let mut skipped = Vec::new();

    macro_rules! fill {
        ($field:ident, $current:expr, $value:expr) => {
            if let Some(v) = $value {
                if $current.is_none() || overwrite {
                    patch.$field = Some(Some(v));
                    applied.push(stringify!($field).to_string());
                } else {
                    skipped.push(stringify!($field).to_string());
                }
            }
        };
    }
    fill!(
        started_at,
        dive.started_at,
        summary
            .started_at
            .map(|s| s.value.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
    );
    fill!(
        duration_s,
        dive.duration_s,
        summary.duration_s.map(|s| s.value)
    );
    fill!(
        max_depth_m,
        dive.max_depth_m,
        summary.max_depth_m.map(|s| s.value)
    );
    fill!(
        avg_depth_m,
        dive.avg_depth_m,
        summary.avg_depth_m.map(|s| s.value)
    );
    // Dive logs record the (coldest) bottom temperature.
    fill!(
        water_temp_c,
        dive.water_temp_c,
        summary.min_temp_c.map(|s| s.value)
    );
    if summary.surface_latitude.is_some() && summary.surface_longitude.is_some() {
        if (dive.surface_latitude.is_none() && dive.surface_longitude.is_none()) || overwrite {
            patch.surface_latitude = Some(summary.surface_latitude.map(|s| s.value));
            patch.surface_longitude = Some(summary.surface_longitude.map(|s| s.value));
            patch.location_source = Some(Some(rec.source.clone()));
            applied.push("surface_position".into());
        } else {
            skipped.push("surface_position".into());
        }
    }
    if let Some(n) = summary.dive_number
        && dive.dive_number.is_none()
    {
        patch.dive_number = Some(Some(n.value as i64));
        applied.push("dive_number".into());
    }
    if !applied.is_empty() {
        dives::update(db, dive_id, patch)?;
        provenance::record(
            db,
            NewEvent::system("DIVE", dive_id, "TELEMETRY_APPLIED").details(json!({
                "stream_id": rec.id, "source": rec.source, "fields": applied, "overwrite": overwrite
            })),
        )?;
    }
    Ok((applied, skipped))
}

/// Profiles of every stream aligned to a video, re-timed to the video clock and downsampled.
pub fn video_profiles(db: &Db, media_asset_id: &str, max_hz: f64) -> AppResult<Vec<VideoProfile>> {
    let mut out = Vec::new();
    for a in repo::alignments_for_media(db, media_asset_id)? {
        let rec = repo::get(db, &a.telemetry_stream_id)?;
        let stream = load_stream(&rec)?.downsample(max_hz);
        let aligned = AlignedTelemetry::new(stream, a.offset_s);
        out.push(VideoProfile {
            stream_id: rec.id,
            source: rec.source,
            offset_s: a.offset_s,
            method: a.method,
            covered_range: aligned.covered_video_range(),
            samples: aligned.video_timeline(),
        });
    }
    Ok(out)
}

/// Full-resolution stream samples (downsampled to `max_hz`) on the stream's own clock.
pub fn stream_profile(db: &Db, stream_id: &str, max_hz: f64) -> AppResult<Vec<TelemetrySample>> {
    let rec = repo::get(db, stream_id)?;
    Ok(load_stream(&rec)?.downsample(max_hz).samples)
}

/// Clock-based offset suggestion for a (video, stream) pair.
pub fn suggest_offset(db: &Db, media_asset_id: &str, stream_id: &str) -> AppResult<Option<f64>> {
    let asset = media::get(db, media_asset_id)?;
    let rec = repo::get(db, stream_id)?;
    let stream = load_stream(&rec)?;
    let recorded = asset
        .recorded_at
        .as_deref()
        .and_then(|r| chrono::DateTime::parse_from_rfc3339(r).ok())
        .map(|t| t.with_timezone(&chrono::Utc));
    Ok(estimate_offset(recorded, &stream))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::media::NewMediaAsset;

    const CSV: &str = "timestamp,depth (m),temp (C)\n2027-07-14T09:30:00Z,0,29\n2027-07-14T09:30:30Z,12,28\n2027-07-14T09:31:00Z,18,27.5\n2027-07-14T09:31:30Z,0,29\n";

    fn setup() -> (Db, LibraryPaths, tempfile::TempDir) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = LibraryPaths::new(tmp.path().join("lib"));
        paths.ensure().unwrap();
        let db = Db::open(&paths.db_path()).unwrap();
        (db, paths, tmp)
    }

    #[test]
    fn import_fills_empty_dive_fields_and_aligns_videos_by_clock() {
        let (db, paths, tmp) = setup();
        let dive = dives::create(
            &db,
            DivePatch {
                max_depth_m: Some(Some(20.0)), // user-entered: must be preserved
                ..Default::default()
            },
        )
        .unwrap();
        media::insert(
            &db,
            "v1",
            &NewMediaAsset {
                dive_id: Some(dive.id.clone()),
                kind: "VIDEO".into(),
                file_name: "a.mp4".into(),
                file_size_bytes: 1,
                recorded_at: Some("2027-07-14T09:30:15.000Z".into()),
                source: "LOCAL_FILE".into(),
                original_path: "/a.mp4".into(),
                ..Default::default()
            },
        )
        .unwrap();
        media::insert(
            &db,
            "v2",
            &NewMediaAsset {
                dive_id: Some(dive.id.clone()),
                kind: "VIDEO".into(),
                file_name: "b.mp4".into(),
                file_size_bytes: 1,
                source: "LOCAL_FILE".into(),
                original_path: "/b.mp4".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let csv_path = tmp.path().join("dive.csv");
        std::fs::write(&csv_path, CSV).unwrap();

        let result = import_file(&db, &paths, &dive.id, &csv_path, false).unwrap();
        assert_eq!(result.stream.source, "CSV");
        assert_eq!(result.stream.sample_count, 4);
        assert!(result.stream.has_depth && result.stream.has_temperature && !result.stream.has_gps);
        assert!(result.applied_fields.contains(&"duration_s".to_string()));
        assert!(result.applied_fields.contains(&"water_temp_c".to_string()));
        assert!(result.skipped_fields.contains(&"max_depth_m".to_string()));
        assert_eq!(result.aligned_media.len(), 1);
        assert_eq!(result.aligned_media[0].offset_s, 15.0);
        assert_eq!(result.unaligned_media, vec!["v2".to_string()]);

        let d = dives::get(&db, &dive.id).unwrap();
        assert_eq!(d.max_depth_m, Some(20.0));
        assert_eq!(d.duration_s, Some(90.0));
        assert_eq!(d.water_temp_c, Some(27.5));
        let prov = dives::provenance(&db, &dive.id).unwrap();
        let dur = prov.iter().find(|p| p.field == "duration_s").unwrap();
        assert_eq!(dur.source, "CSV");
        assert_eq!(dur.source_ref.as_deref(), Some("dive.csv"));
        let depth = prov.iter().find(|p| p.field == "max_depth_m").unwrap();
        assert_eq!(depth.source, "MANUAL");

        // Video time 15 s → telemetry 30 s → 12 m.
        let profiles = video_profiles(&db, "v1", 2.0).unwrap();
        assert_eq!(profiles.len(), 1);
        let aligned = AlignedTelemetry::new(load_stream(&result.stream).unwrap(), 15.0);
        assert_eq!(aligned.at_video_time(15.0).unwrap().depth_m, Some(12.0));
        assert_eq!(profiles[0].covered_range, Some((-15.0, 75.0)));

        // Manual override is remembered and re-suggestion still works.
        repo::upsert_alignment(&db, "v1", &result.stream.id, 17.0, "MANUAL").unwrap();
        assert_eq!(video_profiles(&db, "v1", 2.0).unwrap()[0].method, "MANUAL");
        assert_eq!(
            suggest_offset(&db, "v1", &result.stream.id).unwrap(),
            Some(15.0)
        );
        assert_eq!(suggest_offset(&db, "v2", &result.stream.id).unwrap(), None);

        // Overwrite replaces the manual depth and records the new source.
        let stream = load_stream(&result.stream).unwrap();
        let (applied, _) = apply_summary(&db, &dive.id, &result.stream, &stream, true).unwrap();
        assert!(applied.contains(&"max_depth_m".to_string()));
        assert_eq!(dives::get(&db, &dive.id).unwrap().max_depth_m, Some(18.0));
    }

    #[test]
    fn rejects_unknown_files() {
        let (db, paths, tmp) = setup();
        let dive = dives::create(&db, DivePatch::default()).unwrap();
        let p = tmp.path().join("notes.txt");
        std::fs::write(&p, "hello there").unwrap();
        let err = import_file(&db, &paths, &dive.id, &p, false).unwrap_err();
        assert_eq!(err.code(), "invalid");
        assert!(repo::list_for_dive(&db, &dive.id).unwrap().is_empty());
    }
}
