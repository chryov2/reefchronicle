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
