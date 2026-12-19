//! `reef_match` job: scores one observation against candidate entities with the worker's
//! `match_candidates` job for all three methods (appearance / location / combined) so that the
//! validation module can compare them, then stores ranked UNVERIFIED proposals.

use std::sync::Arc;

use serde_json::{Value, json};

use super::{BoxFuture, JobContext, JobRunner};
use crate::db::reef as repo;
use crate::error::{AppError, AppResult};
use crate::reef;
use crate::worker_manager::WorkerManager;

pub const KIND: &str = "reef_match";

pub struct ReefMatchRunner {
    pub worker: Arc<WorkerManager>,
}

impl JobRunner for ReefMatchRunner {
    fn run<'a>(&'a self, ctx: JobContext) -> BoxFuture<'a, AppResult<Value>> {
        Box::pin(async move { run(&self.worker, ctx).await })
    }
}

async fn run(worker: &Arc<WorkerManager>, ctx: JobContext) -> AppResult<Value> {
    let observation_id = ctx
        .job
        .params
        .get("observation_id")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::Invalid("reef_match needs observation_id".into()))?
        .to_string();
    let obs = repo::get_observation(&ctx.db, &observation_id)?;
    let candidates = reef::gather_candidates(&ctx.db, &obs)?;
    if candidates.is_empty() {
        repo::update_observation(
            &ctx.db,
            &observation_id,
            json!({ "match_status": "UNMATCHED" }),
        )?;
        return Ok(
            json!({ "observation_id": observation_id, "candidate_count": 0, "methods": [] }),
        );
    }
    repo::supersede_proposals(&ctx.db, &observation_id, Some(&ctx.job.id))?;
    let workspace = ctx.paths.job_dir(&ctx.job.id);
    tokio::fs::create_dir_all(&workspace).await?;

    let mut summary = Vec::new();
    for (i, method) in reef::METHODS.iter().enumerate() {
        if ctx.cancel.is_cancelled() {
            return Err(AppError::internal("cancelled"));
        }
        ctx.progress.report(
            "match",
            i as f64 / reef::METHODS.len() as f64,
            Some(&format!(
                "Scoring {} candidates ({})",
                candidates.len(),
                method.to_lowercase()
            )),
        );
        let worker_job_id = format!("{}-{}", ctx.job.id, method.to_lowercase());
        let ws = workspace.join(method.to_lowercase());
        tokio::fs::create_dir_all(&ws).await?;
        let mut events = worker.subscribe(&worker_job_id);
        worker
            .request(
                "job.start",
                json!({
                    "kind": "match_candidates",
                    "job_id": worker_job_id,
                    "workspace_dir": ws.to_string_lossy(),
                    "params": reef::match_params(&obs, &candidates, method),
                }),
            )
            .await?;
        let result = loop {
            tokio::select! {
                _ = ctx.cancel.cancelled() => {
                    let _ = worker.request("job.cancel", json!({ "job_id": worker_job_id })).await;
                    worker.unsubscribe(&worker_job_id);
                    return Err(AppError::internal("cancelled"));
                }
                ev = events.recv() => {
                    let Some(ev) = ev else { break Err(AppError::Worker("AI worker connection lost".into())) };
                    match ev.event.as_str() {
                        "job.finished" => break Ok(ev.data.get("result").cloned().unwrap_or(Value::Null)),
                        "job.failed" => {
                            let msg = ev.data.pointer("/error/message").and_then(Value::as_str).unwrap_or("match job failed");
                            break Err(AppError::Worker(msg.to_string()));
                        }
                        "job.cancelled" => break Err(AppError::internal("cancelled")),
                        _ => {}
                    }
                }
            }
        };
        worker.unsubscribe(&worker_job_id);
        let result = result?;
        let path = result
            .get("matches_path")
            .and_then(Value::as_str)
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| ws.join("matches.json"));
        let raw = tokio::fs::read(&path).await?;
        let matches: Value = serde_json::from_slice(&raw)?;
        let stored = reef::store_match_results(&ctx.db, &observation_id, &ctx.job.id, &matches)?;
        summary.push(json!({ "method": method, "proposals": stored.iter().filter(|p| p.method == *method && p.status == "UNVERIFIED").count() }));
    }
    (ctx.emit)("reef:update", json!({ "observation_id": observation_id }));
    Ok(
        json!({ "observation_id": observation_id, "candidate_count": candidates.len(), "methods": summary }),
    )
}

#[cfg(test)]
mod e2e_tests {
    //! Real worker (mock adapters, no downloads): analyze → observation → new entity →
    //! second observation → `reef_match` through the worker → confirm → longitudinal history.
    //! Run with `cargo test -- --ignored reef_match_end_to_end`.
    use super::*;
    use crate::db::analysis as arepo;
    use crate::db::media::NewMediaAsset;
    use crate::db::{Db, jobs as job_repo, media};
    use crate::jobs::worker_jobs::{self, WorkerJobRunner};
    use crate::jobs::{Emitter, JobManager};
    use crate::media::ffmpeg::{Ffmpeg, testutil::synth_video};
    use crate::paths::LibraryPaths;
    use crate::reef::{DecisionRequest, MatchDecision, NewObservationRequest};
    use serde_json::Map;
    use std::time::Duration;

    async fn wait(db: &Db, id: &str) -> crate::db::models::Job {
        for _ in 0..1200 {
            let j = job_repo::get(db, id).unwrap();
            if j.is_terminal() {
                return j;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("job {id} did not finish");
    }

    #[tokio::test]
    #[ignore = "spawns the real Python worker via uv"]
    async fn reef_match_end_to_end_with_real_worker() {
        let ff = Ffmpeg::locate().await.expect("ffmpeg");
        let tmp = tempfile::tempdir().unwrap();
        let paths = LibraryPaths::new(tmp.path().join("lib"));
        paths.ensure().unwrap();
        let db = Db::open(&paths.db_path()).unwrap();
        let video = tmp.path().join("reef.mp4");
        synth_video(&ff, &video, 4.0).await.unwrap();
        let (summary, _) = ff.probe(&video).await.unwrap();
        media::insert(
            &db,
            "m1",
            &NewMediaAsset {
                kind: "VIDEO".into(),
                file_name: "reef.mp4".into(),
                file_size_bytes: 1,
                duration_s: summary.duration_s,
                source: "LOCAL_FILE".into(),
                original_path: video.to_string_lossy().into(),
                ..Default::default()
            },
        )
        .unwrap();
        for role in ["DETECTOR", "SEGMENTER", "TRACKER", "CLASSIFIER", "EMBEDDER"] {
            // SAFETY: test-only setup before the worker is spawned.
            unsafe { std::env::set_var(format!("REEFCHRONICLE_ADAPTER_{role}"), "mock") };
        }
        let worker = WorkerManager::new(paths.clone(), Arc::new(|_| {}));
        let emit: Emitter = Arc::new(|_, _| {});
        let manager = JobManager::new(db.clone(), paths.clone(), emit, 1);
        manager.register(
            worker_jobs::ANALYZE,
            Arc::new(WorkerJobRunner {
                worker: worker.clone(),
            }),
        );
        manager.register(
            KIND,
            Arc::new(ReefMatchRunner {
                worker: worker.clone(),
            }),
        );

        let job = manager
            .enqueue(
                worker_jobs::ANALYZE,
                Some("MEDIA"),
                Some("m1"),
                json!({ "media_asset_id": "m1", "categories": ["hard coral"], "sample_fps": 2 }),
            )
            .unwrap();
        assert_eq!(wait(&db, &job.id).await.status, "SUCCEEDED");
        let encs = arepo::encounters_for_media(&db, "m1").unwrap();
        assert!(encs.len() >= 2, "need two encounters, got {}", encs.len());
        // Mock output is demonstration data; treat these as reef features for the plumbing test.
        for e in &encs {
            db.lock()
                .execute(
                    "UPDATE encounters SET kind = 'REEF_FEATURE' WHERE id = ?1",
                    [&e.id],
                )
                .unwrap();
        }

        let site = repo::create_site(
            &db,
            json!({"name": "Test reef", "latitude": -8.67, "longitude": 115.21}),
        )
        .unwrap();
        let project = repo::create_project(&db, json!({"name": "Validation"})).unwrap();
        let plot = repo::create_plot(
            &db,
            &project.id,
            Map::from_iter([("site_id".to_string(), json!(site.id))]),
        )
        .unwrap();

        let req = |enc: &str| NewObservationRequest {
            encounter_id: enc.into(),
            project_id: project.id.clone(),
            plot_id: Some(plot.id.clone()),
            survey_id: None,
            depth_m: Some(9.0),
            condition: None,
            coverage_note: None,
            notes: None,
            landmarks: Some(vec!["pin-1".into()]),
        };
        let first = reef::observe_encounter(&db, &req(&encs[0].id)).unwrap();
        let first = reef::decide(
            &db,
            &DecisionRequest {
                observation_id: first.id.clone(),
                decision: MatchDecision::CreateNew,
                proposal_id: None,
                entity: None,
                note: Some("first sighting".into()),
                reviewer_role: None,
            },
        )
        .unwrap();
        let entity_id = first.entity_id.clone().expect("entity created");

        let second = reef::observe_encounter(&db, &req(&encs[1].id)).unwrap();
        let mj = manager
            .enqueue(
                KIND,
                Some("OBSERVATION"),
                Some(&second.id),
                json!({ "observation_id": second.id }),
            )
            .unwrap();
        let done = wait(&db, &mj.id).await;
        assert_eq!(done.status, "SUCCEEDED", "{:?}", done.error);
        let proposals = repo::proposals_for_observation(&db, &second.id).unwrap();
        let methods: std::collections::BTreeSet<&str> =
            proposals.iter().map(|p| p.method.as_str()).collect();
        assert_eq!(methods.len(), 3, "one ranked list per method: {methods:?}");
        assert!(
            proposals
                .iter()
                .all(|p| p.status == "UNVERIFIED" && p.candidate_entity_id == entity_id)
        );
        let combined = proposals.iter().find(|p| p.method == "COMBINED").unwrap();
        assert!(combined.overall_score > 0);

        let decided = reef::decide(
            &db,
            &DecisionRequest {
                observation_id: second.id.clone(),
                decision: MatchDecision::Confirm,
                proposal_id: Some(combined.id.clone()),
                entity: None,
                note: None,
                reviewer_role: None,
            },
        )
        .unwrap();
        assert_eq!(decided.match_status, "MATCHED");
        assert_eq!(decided.entity_id.as_deref(), Some(entity_id.as_str()));
        let history = reef::entity_history(&db, &entity_id).unwrap();
        assert_eq!(history.observations.len(), 2);
        worker.shutdown().await;
    }
}
