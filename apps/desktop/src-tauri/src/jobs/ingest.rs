//! `media_ingest` job: hash → duplicate check → thumbnail + filmstrip → playback proxy.
//! Every stage is idempotent, so a retry or a resumed job only does the missing work.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use tokio::sync::RwLock;

use super::{BoxFuture, JobContext, JobRunner};
use crate::db::models::MediaAsset;
use crate::db::provenance::{self, NewEvent};
use crate::db::{Db, media};
use crate::error::{AppError, AppResult};
use crate::media::ffmpeg::Ffmpeg;

pub const KIND: &str = "media_ingest";
pub const THUMB_WIDTH: u32 = 480;
pub const FILMSTRIP_FRAMES: u32 = 48;
pub const FILMSTRIP_WIDTH: u32 = 160;

pub struct IngestRunner {
    pub ffmpeg: Arc<RwLock<Option<Ffmpeg>>>,
}

impl JobRunner for IngestRunner {
    fn run<'a>(&'a self, ctx: JobContext) -> BoxFuture<'a, AppResult<Value>> {
        Box::pin(async move {
            let asset_id = ctx
                .job
                .subject_id
                .clone()
                .ok_or_else(|| AppError::Invalid("media_ingest needs a media asset".into()))?;
            let force = ctx
                .job
                .params
                .get("force")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let skip_proxy = ctx
                .job
                .params
                .get("skip_proxy")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let ffmpeg = self.ffmpeg.read().await.clone();
            let ffmpeg = ffmpeg.ok_or_else(|| {
                AppError::Ffmpeg("FFmpeg is not available; install it and retry the job".into())
            })?;
            run_ingest(&ctx, &ffmpeg, &asset_id, force, skip_proxy).await
        })
    }
}

fn emit_media(ctx: &JobContext, db: &Db, id: &str) {
    if let Ok(asset) = media::get(db, id) {
        (ctx.emit)(
            "media:update",
            serde_json::to_value(asset).unwrap_or(Value::Null),
        );
    }
}

async fn run_ingest(
    ctx: &JobContext,
    ffmpeg: &Ffmpeg,
    asset_id: &str,
    force: bool,
    skip_proxy: bool,
) -> AppResult<Value> {
    let db = ctx.db.clone();
    let asset = media::get(&db, asset_id)?;
    let original = PathBuf::from(&asset.original_path);
    if !original.exists() {
        media::set_file_status(&db, asset_id, "MISSING")?;
        emit_media(ctx, &db, asset_id);
        return Err(AppError::NotFound(format!(
            "source file is missing: {}",
            original.display()
        )));
    }
    let out_dir = ctx.paths.asset_dir(asset_id);
    tokio::fs::create_dir_all(&out_dir).await?;

    // Stage 1: content hash and duplicate detection.
    let mut duplicate_of: Option<String> = asset.duplicate_of.clone();
    if asset.sha256.is_none() || force {
        media::set_import_status(&db, asset_id, "HASHING", None)?;
        emit_media(ctx, &db, asset_id);
        ctx.progress
            .report("hash", 0.0, Some("Computing SHA-256 fingerprint"));
        let digest = hash_file(ctx, &original).await?;
        media::set_hash(&db, asset_id, &digest)?;
        duplicate_of = media::find_duplicate(&db, &digest, asset_id)?.map(|d| d.id);
        if let Some(dup) = &duplicate_of {
            media::set_import_status(&db, asset_id, "DUPLICATE", Some(dup))?;
            provenance::record(
                &db,
                NewEvent::system("MEDIA", asset_id, "DUPLICATE_DETECTED")
                    .details(json!({ "duplicate_of": dup, "sha256": digest })),
            )?;
        } else {
            media::set_import_status(&db, asset_id, "READY", None)?;
        }
        emit_media(ctx, &db, asset_id);
    } else if asset.import_status != "DUPLICATE" {
        media::set_import_status(&db, asset_id, "READY", None)?;
    }
    if ctx.cancel.is_cancelled() {
        return Err(AppError::internal("cancelled"));
    }

    // Stage 2: thumbnail and filmstrip.
    let asset = media::get(&db, asset_id)?;
    let thumb = out_dir.join("thumb.jpg");
    if !thumb.exists() || force {
        ctx.progress
            .report("thumbnail", 0.0, Some("Generating thumbnail"));
        if asset.kind == "IMAGE" {
            ffmpeg
                .image_thumbnail(&original, &thumb, THUMB_WIDTH)
                .await?;
        } else {
            let at = thumbnail_time(asset.duration_s);
            ffmpeg.thumbnail(&original, &thumb, at, THUMB_WIDTH).await?;
        }
        media::set_derived(&db, asset_id, thumb.to_str(), None)?;
        emit_media(ctx, &db, asset_id);
    }
    let filmstrip = out_dir.join("filmstrip.jpg");
    if asset.kind == "VIDEO" && (!filmstrip.exists() || force) {
        ctx.progress
            .report("filmstrip", 0.5, Some("Generating timeline filmstrip"));
        let duration = asset.duration_s.unwrap_or(1.0).max(0.1);
        match ffmpeg
            .filmstrip(
                &original,
                &filmstrip,
                duration,
                FILMSTRIP_FRAMES,
                FILMSTRIP_WIDTH,
            )
            .await
        {
            Ok(()) => media::set_derived(&db, asset_id, None, filmstrip.to_str())?,
            Err(e) => log::warn!("filmstrip for {asset_id} failed: {e}"),
        }
        emit_media(ctx, &db, asset_id);
    }
    if ctx.cancel.is_cancelled() {
        return Err(AppError::internal("cancelled"));
    }

    // Stage 2b: camera telemetry (GoPro GPMF). Failure here never fails the import.
    if asset.kind == "VIDEO" && asset.has_gpmf {
        ctx.progress
            .report("telemetry", 0.8, Some("Extracting camera GPS telemetry"));
        match crate::telemetry::extract_from_asset(&db, &ctx.paths, ffmpeg, asset_id).await {
            Ok(Some(r)) => log::info!(
                "{asset_id}: GPMF stream {} ({} samples)",
                r.stream.id,
                r.stream.sample_count
            ),
            Ok(None) => log::info!("{asset_id}: no usable GPMF samples"),
            Err(e) => log::warn!("{asset_id}: GPMF extraction failed: {e}"),
        }
        emit_media(ctx, &db, asset_id);
    }

    // Stage 3: playback proxy (skipped for images and duplicates).
    let proxy = out_dir.join("proxy.mp4");
    let is_duplicate = duplicate_of.is_some();
    if asset.kind != "VIDEO" || is_duplicate || skip_proxy {
        media::set_proxy(&db, asset_id, "SKIPPED", None)?;
    } else if proxy.exists() && asset.proxy_status == "READY" && !force {
        // already done
    } else {
        media::set_proxy(&db, asset_id, "RUNNING", None)?;
        emit_media(ctx, &db, asset_id);
        ctx.progress
            .report("proxy", 0.0, Some("Encoding 720p playback proxy"));
        let reporter = ctx.progress.clone();
        let result = ffmpeg
            .proxy(&original, &proxy, asset.duration_s, &ctx.cancel, move |p| {
                reporter.report("proxy", p, Some("Encoding 720p playback proxy"));
            })
            .await;
        match result {
            Ok(r) => {
                media::set_proxy(&db, asset_id, "READY", proxy.to_str())?;
                provenance::record(
                    &db,
                    NewEvent::system("MEDIA", asset_id, "PROXY_GENERATED")
                        .details(json!({ "encoder": r.encoder, "height": 720 })),
                )?;
            }
            Err(e) if ctx.cancel.is_cancelled() => {
                media::set_proxy(&db, asset_id, "PENDING", None)?;
                emit_media(ctx, &db, asset_id);
                return Err(e);
            }
            Err(e) => {
                media::set_proxy(&db, asset_id, "FAILED", None)?;
                emit_media(ctx, &db, asset_id);
                return Err(e);
            }
        }
    }
    emit_media(ctx, &db, asset_id);
    let final_asset: MediaAsset = media::get(&db, asset_id)?;
    Ok(json!({
        "asset_id": asset_id,
        "sha256": final_asset.sha256,
        "duplicate_of": final_asset.duplicate_of,
        "proxy_status": final_asset.proxy_status,
    }))
}

async fn hash_file(ctx: &JobContext, path: &Path) -> AppResult<String> {
    let path = path.to_path_buf();
    let reporter = ctx.progress.clone();
    let cancel = ctx.cancel.clone();
    let digest = tokio::task::spawn_blocking(move || {
        crate::media::hash::sha256_file(
            &path,
            |done, total| {
                reporter.report(
                    "hash",
                    done as f64 / total.max(1) as f64,
                    Some("Computing SHA-256 fingerprint"),
                )
            },
            || cancel.is_cancelled(),
        )
    })
    .await
    .map_err(|e| AppError::internal(format!("hash task: {e}")))??;
    digest.ok_or_else(|| AppError::internal("cancelled"))
}

/// Thumbnail a bit into the clip (10 %, capped at 10 s) to avoid black lead-in frames.
pub fn thumbnail_time(duration_s: Option<f64>) -> f64 {
    match duration_s {
        Some(d) if d > 0.5 => (d * 0.1).min(10.0),
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::media::NewMediaAsset;
    use crate::jobs::{Emitter, JobManager};
    use crate::media::ffmpeg::testutil::synth_video;
    use crate::paths::LibraryPaths;
    use std::sync::Mutex;
    use std::time::Duration;

    #[test]
    fn thumbnail_time_is_safe() {
        assert_eq!(thumbnail_time(None), 0.0);
        assert_eq!(thumbnail_time(Some(0.2)), 0.0);
        assert_eq!(thumbnail_time(Some(30.0)), 3.0);
        assert_eq!(thumbnail_time(Some(600.0)), 10.0);
    }

    #[tokio::test]
    async fn ingest_produces_derived_files_and_detects_duplicates() {
        let Ok(ff) = Ffmpeg::locate().await else {
            eprintln!("skipping: ffmpeg unavailable");
            return;
        };
        let tmp = tempfile::tempdir().unwrap();
        let paths = LibraryPaths::new(tmp.path().join("lib"));
        paths.ensure().unwrap();
        let db = Db::open(&paths.db_path()).unwrap();
        let src_dir = tmp.path().join("src");
        std::fs::create_dir_all(&src_dir).unwrap();
        let v1 = src_dir.join("a.mp4");
        synth_video(&ff, &v1, 2.0).await.unwrap();
        let v2 = src_dir.join("copy of a.mp4");
        std::fs::copy(&v1, &v2).unwrap();

        let events: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let ev = events.clone();
        let emit: Emitter = Arc::new(move |name, _| ev.lock().unwrap().push(name.to_string()));
        let manager = JobManager::new(db.clone(), paths.clone(), emit, 1);
        manager.register(
            KIND,
            Arc::new(IngestRunner {
                ffmpeg: Arc::new(RwLock::new(Some(ff.clone()))),
            }),
        );

        for (id, p) in [("m1", &v1), ("m2", &v2)] {
            let (summary, json) = ff.probe(p).await.unwrap();
            media::insert(
                &db,
                id,
                &NewMediaAsset {
                    kind: "VIDEO".into(),
                    file_name: p.file_name().unwrap().to_string_lossy().into(),
                    file_size_bytes: p.metadata().unwrap().len() as i64,
                    duration_s: summary.duration_s,
                    source: "LOCAL_FILE".into(),
                    original_path: p.to_string_lossy().into(),
                    probe_json: Some(json),
                    ..Default::default()
                },
            )
            .unwrap();
            manager
                .enqueue(KIND, Some("MEDIA"), Some(id), json!({}))
                .unwrap();
        }

        for _ in 0..600 {
            let jobs = crate::db::jobs::list(&db, 10).unwrap();
            if jobs.iter().all(|j| j.is_terminal()) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let jobs = crate::db::jobs::list(&db, 10).unwrap();
        assert!(jobs.iter().all(|j| j.status == "SUCCEEDED"), "{jobs:?}");

        let m1 = media::get(&db, "m1").unwrap();
        assert_eq!(m1.import_status, "READY");
        assert!(m1.sha256.is_some());
        assert!(Path::new(m1.thumbnail_path.as_ref().unwrap()).exists());
        assert!(Path::new(m1.filmstrip_path.as_ref().unwrap()).exists());
        assert_eq!(m1.proxy_status, "READY");
        assert!(Path::new(m1.proxy_path.as_ref().unwrap()).exists());

        let m2 = media::get(&db, "m2").unwrap();
        assert_eq!(m2.import_status, "DUPLICATE");
        assert_eq!(m2.duplicate_of.as_deref(), Some("m1"));
        assert_eq!(m2.proxy_status, "SKIPPED");
        assert_eq!(m1.sha256, m2.sha256);

        // Originals are untouched.
        assert_eq!(std::fs::read(&v1).unwrap(), std::fs::read(&v2).unwrap());
        let names = events.lock().unwrap();
        assert!(names.iter().any(|n| n == "media:update"));
        assert!(names.iter().any(|n| n == "job:update"));
        let prov = provenance::for_subject(&db, "MEDIA", "m2").unwrap();
        assert!(prov.iter().any(|e| e.event_type == "DUPLICATE_DETECTED"));
    }
}
