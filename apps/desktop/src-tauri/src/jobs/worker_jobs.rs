//! Runs AI jobs through the long-lived Python worker and persists their results.
//!
//! The host job id doubles as the worker job id, so the workspace
//! (`<library>/jobs/<job_id>`) and checkpoints survive restarts: a retried job is resumed.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Value, json};

use super::{BoxFuture, JobContext, JobRunner};
use crate::analysis;
use crate::db::analysis as repo;
use crate::db::media;
use crate::error::{AppError, AppResult};
use crate::worker_manager::{WorkerEvent, WorkerManager};

pub const ANALYZE: &str = "analyze_video";
pub const TRACK_OBJECT: &str = "track_object";
pub const SEGMENT_POINT: &str = "segment_point";
pub const MODEL_INSTALL: &str = "model_install";
pub const MATCH_CANDIDATES: &str = "match_candidates";
pub const VALIDATE: &str = "validate_matching";

pub struct WorkerJobRunner {
    pub worker: Arc<WorkerManager>,
}

impl JobRunner for WorkerJobRunner {
    fn run<'a>(&'a self, ctx: JobContext) -> BoxFuture<'a, AppResult<Value>> {
        Box::pin(async move { run_worker_job(&self.worker, ctx).await })
    }
}

/// Picks the proxy when it is ready (same timestamps, faster to decode), else the original.
fn analysis_video_path(asset: &crate::db::models::MediaAsset) -> PathBuf {
    match (asset.proxy_status.as_str(), &asset.proxy_path) {
        ("READY", Some(p)) if PathBuf::from(p).exists() => PathBuf::from(p),
        _ => PathBuf::from(&asset.original_path),
    }
}

async fn run_worker_job(worker: &Arc<WorkerManager>, ctx: JobContext) -> AppResult<Value> {
    let kind = ctx.job.kind.clone();
    let job_id = ctx.job.id.clone();
    let workspace = ctx.paths.job_dir(&job_id);
    tokio::fs::create_dir_all(&workspace).await?;
    let resume = workspace.join("checkpoint.json").exists() || ctx.job.attempts > 1;

    // Build worker params from the host job params.
    let mut params = ctx.job.params.clone();
    let media_id = params
        .get("media_asset_id")
        .and_then(Value::as_str)
        .map(str::to_string);
    let mut run_id: Option<String> = None;
    if let Some(mid) = &media_id {
        let asset = media::get(&ctx.db, mid)?;
        let video = analysis_video_path(&asset);
        if !video.exists() {
            return Err(AppError::NotFound(format!(
                "video file missing: {}",
                video.display()
            )));
        }
        params["video_path"] = json!(video.to_string_lossy());
        if kind == ANALYZE {
            let existing = repo::run_for_job(&ctx.db, &job_id)?;
            let run = match existing {
                Some(r) => r,
                None => repo::insert_run(
                    &ctx.db,
                    mid,
                    &job_id,
                    &kind,
                    &workspace.to_string_lossy(),
                    &params,
                )?,
            };
            run_id = Some(run.id);
        }
    }
    params.as_object_mut().map(|o| o.remove("media_asset_id"));

    let mut events = worker.subscribe(&job_id);
    let started = worker
        .request(
            "job.start",
            json!({
                "kind": kind,
                "job_id": job_id,
                "workspace_dir": workspace.to_string_lossy(),
                "params": params,
                "resume": resume,
            }),
        )
        .await;
    if let Err(e) = started {
        worker.unsubscribe(&job_id);
        if let Some(rid) = &run_id {
            repo::finish_run(
                &ctx.db,
                rid,
                "FAILED",
                None,
                None,
                false,
                0,
                0,
                None,
                Some(&e.to_string()),
            )?;
        }
        return Err(e);
    }
    ctx.progress
        .report("queued", 0.0, Some("Waiting for the AI worker"));

    let outcome: AppResult<Value> = loop {
        tokio::select! {
            _ = ctx.cancel.cancelled() => {
                let _ = worker.request("job.cancel", json!({ "job_id": job_id })).await;
                // Wait briefly for the cancellation acknowledgement so the checkpoint is written.
                let _ = tokio::time::timeout(std::time::Duration::from_secs(15), async {
                    while let Some(ev) = events.recv().await {
                        if matches!(ev.event.as_str(), "job.cancelled" | "job.failed" | "job.finished") { break; }
                    }
                }).await;
                break Err(AppError::internal("cancelled"));
            }
            ev = events.recv() => {
                let Some(ev) = ev else { break Err(AppError::Worker("AI worker connection lost".into())); };
                match handle_event(&ctx, &ev) {
                    Some(result) => break result,
                    None => continue,
                }
            }
        }
    };
    worker.unsubscribe(&job_id);

    // Persist results.
    match (&outcome, kind.as_str()) {
        (Ok(result), ANALYZE) => {
            let rid = run_id
                .clone()
                .ok_or_else(|| AppError::internal("missing run"))?;
            let analysis_path = result
                .get("analysis_path")
                .and_then(Value::as_str)
                .map(PathBuf::from)
                .unwrap_or_else(|| workspace.join("analysis.json"));
            ctx.progress
                .report("import", 0.98, Some("Saving encounters"));
            let imported = analysis::import_analysis(&ctx.db, &rid, &analysis_path)?;
            repo::finish_run(
                &ctx.db,
                &rid,
                "SUCCEEDED",
                Some(&analysis_path.to_string_lossy()),
                result.get("provenance"),
                imported.mock,
                imported.detection_count,
                imported.encounters.len() as i64,
                result.get("timings"),
                None,
            )?;
            (ctx.emit)(
                "analysis:update",
                json!({ "media_asset_id": media_id, "run_id": rid, "encounter_count": imported.encounters.len(), "mock": imported.mock }),
            );
            Ok(json!({
                "run_id": rid,
                "encounter_count": imported.encounters.len(),
                "detection_count": imported.detection_count,
                "mock": imported.mock,
            }))
        }
        (Ok(result), TRACK_OBJECT) => {
            let mid = media_id.ok_or_else(|| AppError::internal("missing media"))?;
            let path = result
                .get("track_path")
                .and_then(Value::as_str)
                .ok_or_else(|| AppError::Worker("track job returned no track_path".into()))?;
            let category = ctx
                .job
                .params
                .get("category")
                .and_then(Value::as_str)
                .unwrap_or("object");
            let mock = result.get("mock").and_then(Value::as_bool).unwrap_or(false);
            let enc = analysis::import_manual_track(
                &ctx.db,
                &mid,
                std::path::Path::new(path),
                result.get("thumbnail_path").and_then(Value::as_str),
                category,
                mock,
            )?;
            (ctx.emit)(
                "analysis:update",
                json!({ "media_asset_id": mid, "encounter_id": enc.id }),
            );
            Ok(json!({ "encounter_id": enc.id, "mock": mock }))
        }
        (Ok(result), _) => Ok(result.clone()),
        (Err(e), ANALYZE) => {
            if let Some(rid) = &run_id {
                let status = if ctx.cancel.is_cancelled() {
                    "CANCELLED"
                } else {
                    "FAILED"
                };
                repo::finish_run(
                    &ctx.db,
                    rid,
                    status,
                    None,
                    None,
                    false,
                    0,
                    0,
                    None,
                    Some(&e.to_string()),
                )?;
            }
            Err(AppError::Worker(e.to_string()))
        }
        (Err(e), _) => Err(AppError::Worker(e.to_string())),
    }
}

/// Maps worker events onto job progress. Returns `Some` on a terminal event.
fn handle_event(ctx: &JobContext, ev: &WorkerEvent) -> Option<AppResult<Value>> {
    let d = &ev.data;
    match ev.event.as_str() {
        "job.started" => {
            ctx.progress.report(
                d.get("stage").and_then(Value::as_str).unwrap_or("starting"),
                0.0,
                Some("Started"),
            );
            None
        }
        "job.progress" => {
            let stage = d.get("stage").and_then(Value::as_str).unwrap_or("working");
            let p = d.get("progress").and_then(Value::as_f64).unwrap_or(0.0);
            let msg = d.get("message").and_then(Value::as_str);
            ctx.progress.report(stage, stage_weighted(stage, p), msg);
            None
        }
        "job.partial" => {
            (ctx.emit)(
                "analysis:partial",
                json!({ "job_id": ctx.job.id, "data": d }),
            );
            None
        }
        "job.finished" => Some(Ok(d.get("result").cloned().unwrap_or(Value::Null))),
        "job.failed" => {
            let err = d.get("error");
            let msg = err
                .and_then(|e| e.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("AI job failed");
            let code = err
                .and_then(|e| e.get("code"))
                .and_then(Value::as_str)
                .unwrap_or("worker_error");
            Some(Err(AppError::Worker(format!("{code}: {msg}"))))
        }
        "job.cancelled" => Some(Err(AppError::internal("cancelled"))),
        _ => None,
    }
}

/// Coarse overall progress for the analysis pipeline so the bar moves monotonically.
fn stage_weighted(stage: &str, p: f64) -> f64 {
    let (start, end) = match stage {
        "probe" | "starting" => (0.0, 0.02),
        "detect" => (0.02, 0.25),
        "group" | "encounters" => (0.25, 0.27),
        "track" => (0.27, 0.85),
        "describe" => (0.85, 0.96),
        "finalize" => (0.96, 0.98),
        _ => (0.0, 1.0),
    };
    (start + (end - start) * p.clamp(0.0, 1.0)).clamp(0.0, 0.98)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_weights_are_monotonic_and_bounded() {
        assert!(stage_weighted("detect", 1.0) <= stage_weighted("track", 0.0) + 1e-9);
        assert!(stage_weighted("track", 1.0) <= stage_weighted("describe", 0.0) + 1e-9);
        assert!(stage_weighted("finalize", 1.0) < 1.0);
        assert_eq!(stage_weighted("unknown", 0.5), 0.5);
    }
}

#[cfg(test)]
mod e2e_tests {
    //! Drives the real Python worker (mock adapters, no model downloads) through the job
    //! manager on a synthetic clip. Requires `uv`; run with `cargo test -- --ignored`.
    use super::*;
    use crate::db::media::NewMediaAsset;
    use crate::db::{Db, jobs as job_repo, media};
    use crate::jobs::{Emitter, JobManager};
    use crate::media::ffmpeg::{Ffmpeg, testutil::synth_video};
    use crate::paths::LibraryPaths;
    use std::time::Duration;

    #[tokio::test]
    #[ignore = "spawns the real Python worker via uv"]
    async fn analyze_video_end_to_end_with_mock_adapters() {
        let ff = Ffmpeg::locate().await.expect("ffmpeg");
        let tmp = tempfile::tempdir().unwrap();
        let paths = LibraryPaths::new(tmp.path().join("lib"));
        paths.ensure().unwrap();
        let db = Db::open(&paths.db_path()).unwrap();
        let video = tmp.path().join("clip.mp4");
        synth_video(&ff, &video, 4.0).await.unwrap();
        let (summary, _) = ff.probe(&video).await.unwrap();
        media::insert(
            &db,
            "m1",
            &NewMediaAsset {
                kind: "VIDEO".into(),
                file_name: "clip.mp4".into(),
                file_size_bytes: 1,
                duration_s: summary.duration_s,
                source: "LOCAL_FILE".into(),
                original_path: video.to_string_lossy().into(),
                ..Default::default()
            },
        )
        .unwrap();

        // Force mock adapters regardless of what is installed on this machine.
        for role in [
            "DETECTOR",
            "SEGMENTER",
            "TRACKER",
            "CLASSIFIER",
            "EMBEDDER",
            "REIDENTIFIER",
        ] {
            // SAFETY: test-only, single-threaded setup before the worker is spawned.
            unsafe { std::env::set_var(format!("REEFCHRONICLE_ADAPTER_{role}"), "mock") };
        }
        let events: Arc<std::sync::Mutex<Vec<String>>> = Arc::new(std::sync::Mutex::new(vec![]));
        let ev = events.clone();
        let worker = WorkerManager::new(
            paths.clone(),
            Arc::new(move |e| ev.lock().unwrap().push(e.event.clone())),
        );
        let emit: Emitter = Arc::new(|_, _| {});
        let manager = JobManager::new(db.clone(), paths.clone(), emit, 1);
        manager.register(
            ANALYZE,
            Arc::new(WorkerJobRunner {
                worker: worker.clone(),
            }),
        );

        let job = manager
            .enqueue(
                ANALYZE,
                Some("MEDIA"),
                Some("m1"),
                json!({ "media_asset_id": "m1", "categories": ["fish", "turtle"], "sample_fps": 2 }),
            )
            .unwrap();
        let mut done = None;
        for _ in 0..1200 {
            let j = job_repo::get(&db, &job.id).unwrap();
            if j.is_terminal() {
                done = Some(j);
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let job = done.expect("job finished");
        assert_eq!(job.status, "SUCCEEDED", "{:?}", job.error);
        let encs = repo::encounters_for_media(&db, "m1").unwrap();
        assert!(!encs.is_empty(), "mock pipeline should yield encounters");
        assert!(encs.iter().all(|e| e.mock), "mock output must be flagged");
        assert!(encs.iter().all(|e| e.verification_state == "AI_UNVERIFIED"));
        let tracks = repo::tracks_for_media(&db, "m1").unwrap();
        assert_eq!(tracks.len(), encs.len());
        for t in &tracks {
            let raw = std::fs::read(&t.geometry_path).unwrap();
            let g: Value = serde_json::from_slice(&raw).unwrap();
            assert!(
                g["frames"]
                    .as_array()
                    .map(|f| !f.is_empty())
                    .unwrap_or(false)
            );
        }
        let run = repo::run_for_job(&db, &job.id).unwrap().unwrap();
        assert_eq!(run.status, "SUCCEEDED");
        assert!(run.mock);
        assert!(events.lock().unwrap().iter().any(|e| e == "job.progress"));
        assert!(events.lock().unwrap().iter().any(|e| e == "job.finished"));
        worker.shutdown().await;
    }
}

#[cfg(test)]
mod real_model_tests {
    //! Real inference through the host on the CC-licensed fixture clip. Needs the `ml` extra,
    //! installed models and `REEFCHRONICLE_ML_TESTS=1`; run with `cargo test -- --ignored`.
    use super::*;
    use crate::db::media::NewMediaAsset;
    use crate::db::{Db, jobs as job_repo, media};
    use crate::jobs::{Emitter, JobManager};
    use crate::media::ffmpeg::Ffmpeg;
    use crate::paths::LibraryPaths;
    use std::time::Duration;

    #[tokio::test]
    #[ignore = "runs real models on local hardware (minutes)"]
    async fn analyze_real_clip_with_real_models() {
        if std::env::var("REEFCHRONICLE_ML_TESTS").ok().as_deref() != Some("1") {
            eprintln!("skipping: set REEFCHRONICLE_ML_TESTS=1");
            return;
        }
        let fixture: PathBuf = [
            env!("CARGO_MANIFEST_DIR"),
            "..",
            "..",
            "..",
            "services",
            "ai-worker",
            "fixtures",
            "real",
            "titan_triggerfish_chesterfield.mp4",
        ]
        .iter()
        .collect();
        if !fixture.exists() {
            eprintln!("skipping: fixture missing ({})", fixture.display());
            return;
        }
        let ff = Ffmpeg::locate().await.expect("ffmpeg");
        let tmp = tempfile::tempdir().unwrap();
        let paths = LibraryPaths::new(tmp.path().join("lib"));
        paths.ensure().unwrap();
        // Share the user's installed models instead of downloading into the temp library: the
        // host always points the worker at `<library>/models`, so link it to the real one.
        let models = dirs_models();
        if !models.exists() {
            eprintln!("skipping: no installed models at {}", models.display());
            return;
        }
        std::fs::remove_dir_all(paths.models_dir()).ok();
        std::os::unix::fs::symlink(&models, paths.models_dir()).unwrap();
        let db = Db::open(&paths.db_path()).unwrap();
        let (summary, _) = ff.probe(&fixture).await.unwrap();
        media::insert(
            &db,
            "m1",
            &NewMediaAsset {
                kind: "VIDEO".into(),
                file_name: "clip.mp4".into(),
                file_size_bytes: 1,
                duration_s: summary.duration_s,
                source: "LOCAL_FILE".into(),
                original_path: fixture.to_string_lossy().into(),
                ..Default::default()
            },
        )
        .unwrap();
        let worker = WorkerManager::new(paths.clone(), Arc::new(|_| {}));
        let emit: Emitter = Arc::new(|_, _| {});
        let manager = JobManager::new(db.clone(), paths.clone(), emit, 1);
        manager.register(
            ANALYZE,
            Arc::new(WorkerJobRunner {
                worker: worker.clone(),
            }),
        );
        let started = std::time::Instant::now();
        let job = manager
            .enqueue(
                ANALYZE,
                Some("MEDIA"),
                Some("m1"),
                json!({ "media_asset_id": "m1", "end_s": 6.0, "max_tracks": 3 }),
            )
            .unwrap();
        let mut done = None;
        for _ in 0..(20 * 60 * 2) {
            let j = job_repo::get(&db, &job.id).unwrap();
            if j.is_terminal() {
                done = Some(j);
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        let job = done.expect("job finished");
        assert_eq!(job.status, "SUCCEEDED", "{:?}", job.error);
        let encs = repo::encounters_for_media(&db, "m1").unwrap();
        eprintln!(
            "real run: {} encounters in {:.0}s",
            encs.len(),
            started.elapsed().as_secs_f64()
        );
        for e in &encs {
            eprintln!(
                "  {} {:.1}-{:.1}s → {:?} ({})",
                e.category,
                e.start_s,
                e.end_s,
                e.identification.as_ref().map(|i| i.display_name.clone()),
                e.verification_state
            );
        }
        assert!(!encs.is_empty());
        assert!(
            encs.iter().all(|e| !e.mock),
            "real adapters must not be flagged mock"
        );
        worker.shutdown().await;
    }

    fn dirs_models() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_default();
        PathBuf::from(home).join("Library/Application Support/org.reefchronicle.desktop/models")
    }
}
