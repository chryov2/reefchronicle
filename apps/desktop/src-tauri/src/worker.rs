//! Boundary between the Tauri host and the local Python AI worker.
//!
//! Protocol: versioned newline-delimited JSON over the worker's stdin/stdout
//! (docs/ai/worker-protocol.md). Only small control messages cross this
//! boundary. Video frames, masks and other large binary data are exchanged by
//! local file path — never through stdout and never through the Svelte frontend.
//! The worker writes logs to stderr, which is inherited by the host process.

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::time::timeout;

pub const PROTOCOL_VERSION: u32 = 1;

/// First `uv run` may need to create the worker's virtualenv, so allow generous time.
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(60);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);
const WORKER_CMD_ENV: &str = "REEFCHRONICLE_WORKER_CMD";

#[derive(Debug, Serialize)]
pub struct Request<'a> {
    pub v: u32,
    pub id: &'a str,
    pub method: &'a str,
    pub params: Value,
}

#[derive(Debug, Deserialize, PartialEq)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Response {
    Result {
        v: u32,
        id: String,
        result: Value,
    },
    Error {
        v: u32,
        id: String,
        error: ErrorBody,
    },
}

/// Result of the `health` method.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Health {
    pub status: String,
    pub worker_version: String,
    pub protocol_version: u32,
    pub python_version: String,
    /// True while the worker only contains mock adapters (Phase 0).
    pub mock: bool,
}

/// How to launch the worker process. Never run through a shell.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkerCommand {
    pub program: String,
    pub args: Vec<String>,
}

impl WorkerCommand {
    /// `REEFCHRONICLE_WORKER_CMD` (whitespace-separated, no shell quoting) takes precedence,
    /// then the packaged worker once set up (`worker_bundle`). Debug builds fall back to
    /// running the in-repo worker through `uv`.
    pub fn from_env() -> Result<Self, String> {
        if let Ok(raw) = std::env::var(WORKER_CMD_ENV) {
            return Self::parse(&raw);
        }
        if let Some(cmd) = crate::worker_bundle::layout().and_then(|l| l.installed_command()) {
            return Ok(cmd);
        }
        if cfg!(debug_assertions) {
            return Ok(Self::dev_default());
        }
        Err("The AI worker is not set up yet. Open Settings → AI worker and choose Set up.".into())
    }

    pub fn parse(raw: &str) -> Result<Self, String> {
        let mut parts = raw.split_whitespace().map(str::to_owned);
        let program = parts
            .next()
            .ok_or_else(|| format!("{WORKER_CMD_ENV} is empty"))?;
        Ok(Self {
            program,
            args: parts.collect(),
        })
    }

    fn dev_default() -> Self {
        let project: PathBuf = [
            env!("CARGO_MANIFEST_DIR"),
            "..",
            "..",
            "..",
            "services",
            "ai-worker",
        ]
        .iter()
        .collect();
        // Never let `uv run` re-sync an environment the user set up with `--extra ml`:
        // syncing without the extra would uninstall PyTorch. Use the venv as-is when it exists.
        let mut args = vec!["run".to_string(), "--quiet".to_string()];
        if project.join(".venv").exists() {
            args.push("--no-sync".into());
        }
        args.extend([
            "--project".to_string(),
            project.to_string_lossy().into_owned(),
            "reefchronicle-worker".to_string(),
        ]);
        Self {
            program: "uv".into(),
            args,
        }
    }

    fn spawn(&self) -> Result<Child, String> {
        Command::new(&self.program)
            .args(&self.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("failed to start AI worker `{}`: {e}", self.program))
    }
}

pub fn encode(request: &Request<'_>) -> Result<String, String> {
    let mut line = serde_json::to_string(request).map_err(|e| e.to_string())?;
    line.push('\n');
    Ok(line)
}

pub fn decode(line: &str) -> Result<Response, String> {
    let response: Response =
        serde_json::from_str(line).map_err(|e| format!("invalid worker message: {e}"))?;
    let v = match &response {
        Response::Result { v, .. } | Response::Error { v, .. } => *v,
    };
    if v != PROTOCOL_VERSION {
        return Err(format!(
            "worker protocol version {v} is not supported (expected {PROTOCOL_VERSION})"
        ));
    }
    Ok(response)
}

async fn send(stdin: &mut ChildStdin, request: &Request<'_>) -> Result<(), String> {
    let line = encode(request)?;
    stdin
        .write_all(line.as_bytes())
        .await
        .map_err(|e| format!("failed to write to AI worker: {e}"))?;
    stdin
        .flush()
        .await
        .map_err(|e| format!("failed to write to AI worker: {e}"))
}

/// Spawns a worker, requests `health`, then asks it to shut down.
pub async fn health(command: &WorkerCommand) -> Result<Health, String> {
    let mut child = command.spawn()?;
    let mut stdin = child.stdin.take().ok_or("AI worker stdin unavailable")?;
    let stdout = child.stdout.take().ok_or("AI worker stdout unavailable")?;
    let mut lines = BufReader::new(stdout).lines();

    let request = Request {
        v: PROTOCOL_VERSION,
        id: "health",
        method: "health",
        params: Value::Object(Default::default()),
    };
    send(&mut stdin, &request).await?;

    let line = timeout(RESPONSE_TIMEOUT, lines.next_line())
        .await
        .map_err(|_| "AI worker did not respond in time".to_string())?
        .map_err(|e| format!("failed to read from AI worker: {e}"))?
        .ok_or("AI worker exited before responding")?;

    let shutdown = Request {
        v: PROTOCOL_VERSION,
        id: "shutdown",
        method: "shutdown",
        params: Value::Object(Default::default()),
    };
    // Best effort: the health result is still valid if shutdown fails.
    let _ = send(&mut stdin, &shutdown).await;
    drop(stdin);
    if timeout(SHUTDOWN_TIMEOUT, child.wait()).await.is_err() {
        let _ = child.kill().await;
    }

    match decode(&line)? {
        Response::Result { id, result, .. } if id == request.id => serde_json::from_value(result)
            .map_err(|e| format!("unexpected health payload from AI worker: {e}")),
        Response::Result { id, .. } => Err(format!("AI worker answered unknown request id `{id}`")),
        Response::Error { error, .. } => {
            Err(format!("AI worker error {}: {}", error.code, error.message))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn encodes_one_json_object_per_line() {
        let line = encode(&Request {
            v: 1,
            id: "a",
            method: "health",
            params: json!({}),
        })
        .unwrap();
        assert_eq!(
            line,
            "{\"v\":1,\"id\":\"a\",\"method\":\"health\",\"params\":{}}\n"
        );
        assert_eq!(line.matches('\n').count(), 1);
    }

    #[test]
    fn decodes_result_and_error() {
        let ok = decode(r#"{"v":1,"id":"a","type":"result","result":{"x":1}}"#).unwrap();
        assert_eq!(
            ok,
            Response::Result {
                v: 1,
                id: "a".into(),
                result: json!({"x": 1})
            }
        );

        let err = decode(
            r#"{"v":1,"id":"b","type":"error","error":{"code":"unknown_method","message":"nope"}}"#,
        )
        .unwrap();
        assert!(matches!(err, Response::Error { error, .. } if error.code == "unknown_method"));
    }

    #[test]
    fn rejects_other_protocol_versions_and_garbage() {
        assert!(decode(r#"{"v":2,"id":"a","type":"result","result":{}}"#).is_err());
        assert!(decode("not json").is_err());
    }

    #[test]
    fn parses_worker_command_without_a_shell() {
        let cmd = WorkerCommand::parse("  python -m reefchronicle_worker ").unwrap();
        assert_eq!(cmd.program, "python");
        assert_eq!(cmd.args, vec!["-m", "reefchronicle_worker"]);
        assert!(WorkerCommand::parse("   ").is_err());
    }

    /// Requires `uv`; run with `cargo test -- --ignored`.
    #[tokio::test]
    #[ignore = "spawns the real Python worker via uv"]
    async fn health_round_trip_with_python_worker() {
        let health = health(&WorkerCommand::dev_default()).await.unwrap();
        assert_eq!(health.status, "ok");
        assert_eq!(health.protocol_version, PROTOCOL_VERSION);
        // `mock` depends on whether this machine has the ML extra and models installed.
    }
}
