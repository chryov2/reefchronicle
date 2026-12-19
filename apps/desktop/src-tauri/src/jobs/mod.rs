//! Background job manager for local work (hashing, proxies, later worker jobs).
//!
//! Jobs are persisted in SQLite so they survive restarts; unfinished jobs are re-queued when
//! the app starts. Progress is pushed to the frontend as `job:update` events.

pub mod gdrive_jobs;
pub mod ingest;
pub mod reef_jobs;
pub mod worker_jobs;

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

use crate::db::models::Job;
use crate::db::{Db, jobs as repo};
use crate::error::{AppError, AppResult};
use crate::paths::LibraryPaths;

pub type Emitter = Arc<dyn Fn(&str, Value) + Send + Sync>;
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub struct JobContext {
    pub job: Job,
    pub db: Db,
    pub paths: LibraryPaths,
    pub cancel: CancellationToken,
    pub progress: ProgressReporter,
    pub emit: Emitter,
}

pub trait JobRunner: Send + Sync {
    fn run<'a>(&'a self, ctx: JobContext) -> BoxFuture<'a, AppResult<Value>>;
}

/// Throttled progress updates: writes to SQLite and emits at most every 200 ms or on stage change.
#[derive(Clone)]
pub struct ProgressReporter {
    db: Db,
    job_id: String,
    emit: Emitter,
    last: Arc<Mutex<(Instant, Option<String>, f64)>>,
}

impl ProgressReporter {
    pub fn report(&self, stage: &str, progress: f64, message: Option<&str>) {
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        let stage_changed = last.1.as_deref() != Some(stage);
        let due =
            last.0.elapsed() > Duration::from_millis(200) || (progress - last.2).abs() >= 0.05;
        if !(stage_changed || due || progress >= 1.0) {
            return;
        }
        *last = (Instant::now(), Some(stage.to_string()), progress);
        drop(last);
        if let Ok(job) = repo::set_progress(&self.db, &self.job_id, Some(stage), progress, message)
        {
            (self.emit)(
                "job:update",
                serde_json::to_value(job).unwrap_or(Value::Null),
            );
        }
    }
}

pub struct JobManager {
    db: Db,
    paths: LibraryPaths,
    emit: Emitter,
    semaphore: Arc<Semaphore>,
    running: Mutex<HashMap<String, CancellationToken>>,
    runners: Mutex<HashMap<String, Arc<dyn JobRunner>>>,
}

impl JobManager {
    pub fn new(db: Db, paths: LibraryPaths, emit: Emitter, concurrency: usize) -> Arc<Self> {
        Arc::new(Self {
            db,
            paths,
            emit,
            semaphore: Arc::new(Semaphore::new(concurrency.max(1))),
            running: Mutex::new(HashMap::new()),
            runners: Mutex::new(HashMap::new()),
        })
    }

    pub fn register(&self, kind: &str, runner: Arc<dyn JobRunner>) {
        self.runners
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(kind.to_string(), runner);
    }

    /// Creates the job record and schedules it.
    pub fn enqueue(
        self: &Arc<Self>,
        kind: &str,
        subject_type: Option<&str>,
        subject_id: Option<&str>,
        params: Value,
    ) -> AppResult<Job> {
        let job = repo::create(&self.db, kind, subject_type, subject_id, &params)?;
        self.emit_job(&job);
        self.spawn(job.clone());
        Ok(job)
    }

    /// Re-queues jobs that were interrupted by a previous shutdown.
    pub fn resume_unfinished(self: &Arc<Self>) -> AppResult<usize> {
        let jobs = repo::unfinished(&self.db)?;
        let n = jobs.len();
        for job in jobs {
            let job = repo::requeue(&self.db, &job.id)?;
            self.spawn(job);
        }
        Ok(n)
    }

    pub fn cancel(&self, job_id: &str) -> AppResult<Job> {
        let token = self
            .running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(job_id)
            .cloned();
        match token {
            Some(t) => {
                t.cancel();
                repo::get(&self.db, job_id)
            }
            None => {
                let job = repo::get(&self.db, job_id)?;
                if job.status == "QUEUED" {
                    let job = repo::finish(&self.db, job_id, "CANCELLED", None, None)?;
                    self.emit_job(&job);
                    Ok(job)
                } else {
                    Ok(job)
                }
            }
        }
    }

    pub fn retry(self: &Arc<Self>, job_id: &str) -> AppResult<Job> {
        let job = repo::get(&self.db, job_id)?;
        if !job.is_terminal() {
            return Err(AppError::Conflict(format!(
                "job {job_id} is still {}",
                job.status
            )));
        }
        let job = repo::requeue(&self.db, job_id)?;
        self.emit_job(&job);
        self.spawn(job.clone());
        Ok(job)
    }

    /// True when a queued or running job of `kind` exists for the subject.
    pub fn has_active_for(&self, subject_type: &str, subject_id: &str, kind: &str) -> bool {
        repo::unfinished(&self.db)
            .map(|jobs| {
                jobs.iter().any(|j| {
                    j.kind == kind
                        && j.subject_type.as_deref() == Some(subject_type)
                        && j.subject_id.as_deref() == Some(subject_id)
                })
            })
            .unwrap_or(false)
    }

    pub fn running_count(&self) -> usize {
        self.running.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    fn emit_job(&self, job: &Job) {
        (self.emit)(
            "job:update",
            serde_json::to_value(job).unwrap_or(Value::Null),
        );
    }

    fn spawn(self: &Arc<Self>, job: Job) {
        let me = Arc::clone(self);
        let token = CancellationToken::new();
        me.running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(job.id.clone(), token.clone());
        tokio::spawn(async move {
            let _permit = match me.semaphore.clone().acquire_owned().await {
                Ok(p) => p,
                Err(_) => return,
            };
            if token.is_cancelled() {
                me.finish(&job.id, "CANCELLED", None, None);
                return;
            }
            let runner = me
                .runners
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&job.kind)
                .cloned();
            let Some(runner) = runner else {
                me.finish(
                    &job.id,
                    "FAILED",
                    None,
                    Some(&format!("no runner for job kind {}", job.kind)),
                );
                return;
            };
            let started = match repo::mark_started(&me.db, &job.id) {
                Ok(j) => j,
                Err(e) => {
                    log::error!("job {}: {e}", job.id);
                    return;
                }
            };
            me.emit_job(&started);
            let ctx = JobContext {
                job: started,
                db: me.db.clone(),
                paths: me.paths.clone(),
                cancel: token.clone(),
                progress: ProgressReporter {
                    db: me.db.clone(),
                    job_id: job.id.clone(),
                    emit: me.emit.clone(),
                    last: Arc::new(Mutex::new((
                        Instant::now() - Duration::from_secs(1),
                        None,
                        0.0,
                    ))),
                },
                emit: me.emit.clone(),
            };
            let outcome = runner.run(ctx).await;
            match outcome {
                Ok(result) => me.finish(&job.id, "SUCCEEDED", Some(&result), None),
                Err(_) if token.is_cancelled() => me.finish(&job.id, "CANCELLED", None, None),
                Err(e) => me.finish(&job.id, "FAILED", None, Some(&e.to_string())),
            }
        });
    }

    fn finish(&self, job_id: &str, status: &str, result: Option<&Value>, error: Option<&str>) {
        self.running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(job_id);
        match repo::finish(&self.db, job_id, status, result, error) {
            Ok(job) => self.emit_job(&job),
            Err(e) => log::error!("job {job_id}: failed to record {status}: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Sleepy;
    impl JobRunner for Sleepy {
        fn run<'a>(&'a self, ctx: JobContext) -> BoxFuture<'a, AppResult<Value>> {
            Box::pin(async move {
                for i in 0..20 {
                    if ctx.cancel.is_cancelled() {
                        return Err(AppError::internal("cancelled"));
                    }
                    ctx.progress.report("work", i as f64 / 20.0, None);
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                Ok(json!({"done": true}))
            })
        }
    }

    struct Failing;
    impl JobRunner for Failing {
        fn run<'a>(&'a self, _ctx: JobContext) -> BoxFuture<'a, AppResult<Value>> {
            Box::pin(async { Err(AppError::internal("nope")) })
        }
    }

    fn manager() -> (Arc<JobManager>, Arc<AtomicUsize>) {
        let db = Db::open_in_memory().unwrap();
        let events = Arc::new(AtomicUsize::new(0));
        let e2 = events.clone();
        let emit: Emitter = Arc::new(move |_name, _payload| {
            e2.fetch_add(1, Ordering::SeqCst);
        });
        let m = JobManager::new(db, LibraryPaths::new("/tmp/x"), emit, 1);
        m.register("sleepy", Arc::new(Sleepy));
        m.register("failing", Arc::new(Failing));
        (m, events)
    }

    async fn wait_terminal(db: &Db, id: &str) -> Job {
        for _ in 0..200 {
            let j = repo::get(db, id).unwrap();
            if j.is_terminal() {
                return j;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("job did not finish");
    }

    #[tokio::test]
    async fn runs_jobs_sequentially_and_emits_updates() {
        let (m, events) = manager();
        let a = m
            .enqueue("sleepy", Some("T"), Some("1"), json!({}))
            .unwrap();
        let b = m
            .enqueue("sleepy", Some("T"), Some("2"), json!({}))
            .unwrap();
        let ja = wait_terminal(&m.db, &a.id).await;
        let jb = wait_terminal(&m.db, &b.id).await;
        assert_eq!(ja.status, "SUCCEEDED");
        assert_eq!(ja.result, Some(json!({"done": true})));
        assert_eq!(jb.status, "SUCCEEDED");
        assert!(ja.finished_at.unwrap() <= jb.started_at.unwrap());
        assert!(events.load(Ordering::SeqCst) >= 6);
        assert_eq!(m.running_count(), 0);
    }

    #[tokio::test]
    async fn cancel_running_and_queued_jobs() {
        let (m, _) = manager();
        let a = m.enqueue("sleepy", None, None, json!({})).unwrap();
        let b = m.enqueue("sleepy", None, None, json!({})).unwrap();
        tokio::time::sleep(Duration::from_millis(30)).await;
        m.cancel(&a.id).unwrap();
        m.cancel(&b.id).unwrap();
        let ja = wait_terminal(&m.db, &a.id).await;
        let jb = wait_terminal(&m.db, &b.id).await;
        assert_eq!(ja.status, "CANCELLED");
        assert_eq!(jb.status, "CANCELLED");
    }

    #[tokio::test]
    async fn failed_jobs_can_be_retried_and_unknown_kinds_fail() {
        let (m, _) = manager();
        let f = m.enqueue("failing", None, None, json!({})).unwrap();
        let jf = wait_terminal(&m.db, &f.id).await;
        assert_eq!(jf.status, "FAILED");
        assert_eq!(jf.error.as_deref(), Some("nope"));
        let retried = m.retry(&f.id).unwrap();
        assert_eq!(retried.status, "QUEUED");
        let jf = wait_terminal(&m.db, &f.id).await;
        assert_eq!(jf.attempts, 2);

        let u = m.enqueue("unknown", None, None, json!({})).unwrap();
        let ju = wait_terminal(&m.db, &u.id).await;
        assert_eq!(ju.status, "FAILED");
        assert!(ju.error.unwrap().contains("no runner"));
    }

    #[tokio::test]
    async fn resumes_jobs_left_running_by_a_previous_session() {
        let (m, _) = manager();
        let j = repo::create(&m.db, "sleepy", None, None, &json!({})).unwrap();
        repo::mark_started(&m.db, &j.id).unwrap();
        assert_eq!(m.resume_unfinished().unwrap(), 1);
        let done = wait_terminal(&m.db, &j.id).await;
        assert_eq!(done.status, "SUCCEEDED");
        assert_eq!(done.attempts, 2);
    }
}
