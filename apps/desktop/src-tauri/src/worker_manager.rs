//! Long-lived connection to the local Python AI worker.
//!
//! One worker process per app session. Requests are correlated by id; `event` messages are
//! routed to per-job subscribers (the job runner) and to a global listener (the UI). Only small
//! JSON control messages cross this boundary; artifacts stay on disk under the job workspace.

use std::collections::HashMap;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;

use crate::error::{AppError, AppResult};
use crate::paths::LibraryPaths;
use crate::worker::{PROTOCOL_VERSION, WorkerCommand};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WorkerEvent {
    pub event: String,
    pub job_id: Option<String>,
    #[serde(default)]
    pub data: Value,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Message {
    Result {
        v: u32,
        id: String,
        result: Value,
    },
    Error {
        #[allow(dead_code)]
        v: u32,
        id: Option<String>,
        error: ErrorBody,
    },
    Event {
        #[allow(dead_code)]
        v: u32,
        event: String,
        job_id: Option<String>,
        #[serde(default)]
        data: Value,
    },
}

#[derive(Debug, Deserialize)]
struct ErrorBody {
    code: String,
    message: String,
    #[serde(default)]
    details: Value,
}

type Pending = Arc<Mutex<HashMap<String, oneshot::Sender<Result<Value, (String, String)>>>>>;
type JobSubscribers = Arc<Mutex<HashMap<String, mpsc::UnboundedSender<WorkerEvent>>>>;
pub type EventListener = Arc<dyn Fn(&WorkerEvent) + Send + Sync>;

struct Running {
    child: Child,
    stdin: ChildStdin,
}

pub struct WorkerManager {
    command: Mutex<Option<WorkerCommand>>,
    paths: LibraryPaths,
    running: tokio::sync::Mutex<Option<Running>>,
    pending: Pending,
    subscribers: JobSubscribers,
    listener: EventListener,
    next_id: AtomicU64,
    /// Last error from spawning or from the worker exiting unexpectedly.
    pub last_error: Mutex<Option<String>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkerStatus {
    pub running: bool,
    pub command: Option<String>,
    pub last_error: Option<String>,
}

impl WorkerManager {
    pub fn new(paths: LibraryPaths, listener: EventListener) -> Arc<Self> {
        Arc::new(Self {
            command: Mutex::new(None),
            paths,
            running: tokio::sync::Mutex::new(None),
            pending: Arc::new(Mutex::new(HashMap::new())),
            subscribers: Arc::new(Mutex::new(HashMap::new())),
            listener,
            next_id: AtomicU64::new(1),
            last_error: Mutex::new(None),
        })
    }

    pub async fn status(&self) -> WorkerStatus {
        let running = self.running.lock().await.is_some();
        let command = self
            .command
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|c| format!("{} {}", c.program, c.args.join(" ")));
        WorkerStatus {
            running,
            command,
            last_error: self
                .last_error
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
        }
    }

    /// Subscribe to events of one job (before starting it, so nothing is missed).
    pub fn subscribe(&self, job_id: &str) -> mpsc::UnboundedReceiver<WorkerEvent> {
        let (tx, rx) = mpsc::unbounded_channel();
        self.subscribers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(job_id.to_string(), tx);
        rx
    }

    pub fn unsubscribe(&self, job_id: &str) {
        self.subscribers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(job_id);
    }

    async fn ensure_started(self: &Arc<Self>) -> AppResult<()> {
        let mut guard = self.running.lock().await;
        if let Some(r) = guard.as_mut() {
            match r.child.try_wait() {
                Ok(None) => return Ok(()),
                Ok(Some(status)) => {
                    log::warn!("AI worker exited ({status}); restarting");
                }
                Err(e) => log::warn!("AI worker state unknown ({e}); restarting"),
            }
            *guard = None;
            self.fail_all_pending("AI worker exited");
        }
        let command = WorkerCommand::from_env().map_err(AppError::Worker)?;
        *self.command.lock().unwrap_or_else(|e| e.into_inner()) = Some(command.clone());
        let mut child = Command::new(&command.program)
            .args(&command.args)
            .env("REEFCHRONICLE_MODELS_DIR", self.paths.models_dir())
            .env("PYTORCH_ENABLE_MPS_FALLBACK", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| {
                let msg = format!("failed to start AI worker `{}`: {e}", command.program);
                *self.last_error.lock().unwrap_or_else(|p| p.into_inner()) = Some(msg.clone());
                AppError::Worker(msg)
            })?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| AppError::Worker("AI worker stdin unavailable".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AppError::Worker("AI worker stdout unavailable".into()))?;
        *guard = Some(Running { child, stdin });
        drop(guard);
        *self.last_error.lock().unwrap_or_else(|e| e.into_inner()) = None;

        let me = Arc::clone(self);
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                me.handle_line(&line);
            }
            log::warn!("AI worker stdout closed");
            me.fail_all_pending("AI worker closed its output");
            *me.last_error.lock().unwrap_or_else(|e| e.into_inner()) =
                Some("AI worker exited unexpectedly".into());
            let mut guard = me.running.lock().await;
            if let Some(mut r) = guard.take() {
                let _ = r.child.wait().await;
            }
        });
        log::info!(
            "AI worker started: {} {}",
            command.program,
            command.args.join(" ")
        );
        Ok(())
    }

    fn handle_line(&self, line: &str) {
        let msg: Message = match serde_json::from_str(line) {
            Ok(m) => m,
            Err(e) => {
                log::warn!("invalid worker message: {e}: {line}");
                return;
            }
        };
        match msg {
            Message::Result { v, id, result } => {
                if v != PROTOCOL_VERSION {
                    log::warn!("worker protocol version {v} unsupported");
                }
                if let Some(tx) = self
                    .pending
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&id)
                {
                    let _ = tx.send(Ok(result));
                }
            }
            Message::Error { id, error, .. } => {
                if let Some(id) = id
                    && let Some(tx) = self
                        .pending
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(&id)
                {
                    let detail = if error.details.is_null() {
                        error.message
                    } else {
                        format!("{} ({})", error.message, error.details)
                    };
                    let _ = tx.send(Err((error.code, detail)));
                } else {
                    log::warn!(
                        "worker error without request: {}: {}",
                        error.code,
                        error.message
                    );
                }
            }
            Message::Event {
                event,
                job_id,
                data,
                ..
            } => {
                let ev = WorkerEvent {
                    event,
                    job_id,
                    data,
                };
                (self.listener)(&ev);
                if let Some(job_id) = &ev.job_id {
                    let subs = self.subscribers.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(tx) = subs.get(job_id) {
                        let _ = tx.send(ev.clone());
                    }
                }
            }
        }
    }

    fn fail_all_pending(&self, reason: &str) {
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        for (_, tx) in pending.drain() {
            let _ = tx.send(Err(("worker_exited".into(), reason.into())));
        }
    }

    /// Sends a request and waits for its terminal response.
    pub async fn request(self: &Arc<Self>, method: &str, params: Value) -> AppResult<Value> {
        self.ensure_started().await?;
        let id = format!("r{}", self.next_id.fetch_add(1, Ordering::Relaxed));
        let (tx, rx) = oneshot::channel();
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id.clone(), tx);
        let line = serde_json::to_string(&json!({
            "v": PROTOCOL_VERSION, "id": id, "method": method, "params": params
        }))? + "\n";
        {
            let mut guard = self.running.lock().await;
            let running = guard
                .as_mut()
                .ok_or_else(|| AppError::Worker("AI worker is not running".into()))?;
            running
                .stdin
                .write_all(line.as_bytes())
                .await
                .map_err(|e| AppError::Worker(format!("failed to write to AI worker: {e}")))?;
            running
                .stdin
                .flush()
                .await
                .map_err(|e| AppError::Worker(format!("failed to write to AI worker: {e}")))?;
        }
        match timeout(REQUEST_TIMEOUT, rx).await {
            Ok(Ok(Ok(v))) => Ok(v),
            Ok(Ok(Err((code, message)))) => Err(AppError::Worker(format!("{code}: {message}"))),
            Ok(Err(_)) => Err(AppError::Worker("AI worker dropped the request".into())),
            Err(_) => {
                self.pending
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&id);
                Err(AppError::Worker(format!(
                    "AI worker did not answer `{method}` in time"
                )))
            }
        }
    }

    pub async fn shutdown(self: &Arc<Self>) {
        if self.running.lock().await.is_none() {
            return;
        }
        let _ = timeout(Duration::from_secs(5), self.request("shutdown", json!({}))).await;
        let mut guard = self.running.lock().await;
        if let Some(mut r) = guard.take() {
            drop(r.stdin);
            if timeout(Duration::from_secs(10), r.child.wait())
                .await
                .is_err()
            {
                let _ = r.child.kill().await;
            }
        }
    }

    /// Kills the worker (e.g. after a hang) so the next request restarts it.
    pub async fn restart(self: &Arc<Self>) -> AppResult<()> {
        {
            let mut guard = self.running.lock().await;
            if let Some(mut r) = guard.take() {
                let _ = r.child.kill().await;
            }
        }
        self.fail_all_pending("AI worker restarted");
        self.ensure_started().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_event_and_error_messages() {
        let ev: Message = serde_json::from_str(
            r#"{"v":1,"type":"event","event":"job.progress","job_id":"j1","data":{"progress":0.5}}"#,
        )
        .unwrap();
        assert!(matches!(ev, Message::Event { ref event, .. } if event == "job.progress"));
        let err: Message = serde_json::from_str(
            r#"{"v":1,"id":null,"type":"error","error":{"code":"invalid_request","message":"x"}}"#,
        )
        .unwrap();
        assert!(matches!(err, Message::Error { id: None, .. }));
    }

    /// Requires `uv`; run with `cargo test -- --ignored`.
    #[tokio::test]
    #[ignore = "spawns the real Python worker via uv"]
    async fn long_lived_worker_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = LibraryPaths::new(tmp.path());
        paths.ensure().unwrap();
        let m = WorkerManager::new(paths, Arc::new(|_| {}));
        let health = m.request("health", json!({})).await.unwrap();
        assert_eq!(health["status"], "ok");
        let hw = m.request("hardware.info", json!({})).await.unwrap();
        assert!(hw.get("device").is_some());
        let err = m.request("nope", json!({})).await.unwrap_err();
        assert!(err.to_string().contains("unknown_method"));
        m.shutdown().await;
        assert!(!m.status().await.running);
    }
}
