//! The AI worker packaged with release builds.
//!
//! The installer carries a small `uv` sidecar binary and, under `resources/worker/`, the worker
//! wheel plus pinned, hash-locked requirement files (`infra/scripts/package-worker.sh`). Nothing
//! is installed until the user asks: **Settings → AI worker → Set up** runs the `worker_setup`
//! job, which creates a private Python environment inside the library
//! (`<library>/worker-env`, with `uv`-managed Python under `<library>/python`) and installs the
//! base worker. The ML runtime (PyTorch etc., several GB) is a separate, explicit choice.
//! Model weights are installed later through the worker's own `models.install`.
//!
//! Resolution order for the worker command: `REEFCHRONICLE_WORKER_CMD`, then this installed
//! environment, then (debug builds only) the in-repo worker through `uv run`.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::error::{AppError, AppResult};
use crate::jobs::{BoxFuture, JobContext, JobRunner};
use crate::worker::WorkerCommand;

pub const SETUP_KIND: &str = "worker_setup";
const COMPLETE_MARKER: &str = ".reefchronicle-complete.json";
const PYTHON_VERSION: &str = "3.13";

/// Where the packaged pieces are and where the environment goes.
#[derive(Debug, Clone, PartialEq)]
pub struct BundleLayout {
    /// `resources/worker` inside the app bundle (wheel, requirements, manifest).
    pub resources: PathBuf,
    /// The `uv` sidecar next to the app executable.
    pub uv: PathBuf,
    /// The library root; the environment lives in `<library>/worker-env`.
    pub library: PathBuf,
}

static LAYOUT: OnceLock<BundleLayout> = OnceLock::new();

/// Called once at startup with the app's resource directory and library root.
pub fn init(resource_dir: Option<PathBuf>, library: &Path) {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let (Some(res), Some(exe_dir)) = (resource_dir, exe_dir) else {
        return;
    };
    let uv = exe_dir.join(if cfg!(windows) { "uv.exe" } else { "uv" });
    let _ = LAYOUT.set(BundleLayout {
        resources: res.join("worker"),
        uv,
        library: library.to_path_buf(),
    });
}

pub fn layout() -> Option<&'static BundleLayout> {
    LAYOUT.get()
}

impl BundleLayout {
    pub fn env_dir(&self) -> PathBuf {
        self.library.join("worker-env")
    }
    pub fn python_dir(&self) -> PathBuf {
        self.library.join("python")
    }
    fn cache_dir(&self) -> PathBuf {
        self.library.join("cache").join("uv")
    }
    fn bin_dir(&self) -> PathBuf {
        self.env_dir()
            .join(if cfg!(windows) { "Scripts" } else { "bin" })
    }
    fn exe(&self, name: &str) -> PathBuf {
        self.bin_dir().join(if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.to_string()
        })
    }

    /// True when the installer carries the worker (release bundle).
    pub fn bundled(&self) -> bool {
        self.uv.is_file()
            && self.wheel().is_some()
            && self.resources.join("requirements.txt").is_file()
    }

    fn wheel(&self) -> Option<PathBuf> {
        std::fs::read_dir(&self.resources)
            .ok()?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|x| x == "whl"))
    }

    fn marker(&self) -> Option<Value> {
        let raw = std::fs::read(self.env_dir().join(COMPLETE_MARKER)).ok()?;
        serde_json::from_slice(&raw).ok()
    }

    /// The installed worker, when a setup completed.
    pub fn installed_command(&self) -> Option<WorkerCommand> {
        self.marker()?;
        let exe = self.exe("reefchronicle-worker");
        exe.is_file().then(|| WorkerCommand {
            program: exe.to_string_lossy().into_owned(),
            args: vec![],
        })
    }

    pub fn status(&self) -> BundleStatus {
        let marker = self.marker();
        let manifest: Option<Value> = std::fs::read(self.resources.join("manifest.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        let bundled_version = manifest
            .as_ref()
            .and_then(|m| m.get("worker_version"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let installed_version = marker
            .as_ref()
            .and_then(|m| m.get("worker_version"))
            .and_then(Value::as_str)
            .map(str::to_string);
        BundleStatus {
            bundled: self.bundled(),
            installed: self.installed_command().is_some(),
            ml_installed: marker
                .as_ref()
                .and_then(|m| m.get("ml"))
                .and_then(Value::as_bool)
                .unwrap_or(false),
            update_available: installed_version.is_some() && installed_version != bundled_version,
            bundled_version,
            installed_version,
            env_dir: self.env_dir().to_string_lossy().into_owned(),
        }
    }

    /// Creates or updates the environment. `progress(fraction, message)` reports each step;
    /// `cancelled()` is polled between steps and kills a running step.
    pub async fn install(
        &self,
        ml: bool,
        progress: &(dyn Fn(f64, &str) + Send + Sync),
        cancel: &tokio_util::sync::CancellationToken,
    ) -> AppResult<Value> {
        if !self.bundled() {
            return Err(AppError::Worker(
                "this build does not include the packaged AI worker".into(),
            ));
        }
        let wheel = self.wheel().expect("bundled() checked the wheel");
        let requirements = self.resources.join(if ml {
            "requirements-ml.txt"
        } else {
            "requirements.txt"
        });
        if !requirements.is_file() {
            return Err(AppError::Worker(format!(
                "missing {}",
                requirements.display()
            )));
        }
        // A new setup invalidates the previous one until it completes.
        let _ = std::fs::remove_file(self.env_dir().join(COMPLETE_MARKER));
        let python = self.exe("python");
        let env_dir = self.env_dir();
        let steps: Vec<(f64, &str, Vec<String>)> = vec![
            (
                0.05,
                "Installing Python (one-time download)",
                vec![
                    "venv".into(),
                    "--allow-existing".into(),
                    "--python".into(),
                    PYTHON_VERSION.into(),
                    env_dir.to_string_lossy().into_owned(),
                ],
            ),
            (
                0.25,
                if ml {
                    "Installing the AI runtime (PyTorch and friends; several GB)"
                } else {
                    "Installing worker dependencies"
                },
                vec![
                    "pip".into(),
                    "install".into(),
                    "--python".into(),
                    python.to_string_lossy().into_owned(),
                    "--require-hashes".into(),
                    "-r".into(),
                    requirements.to_string_lossy().into_owned(),
                ],
            ),
            (
                0.9,
                "Installing the ReefChronicle worker",
                vec![
                    "pip".into(),
                    "install".into(),
                    "--python".into(),
                    python.to_string_lossy().into_owned(),
                    "--no-deps".into(),
                    "--reinstall".into(),
                    wheel.to_string_lossy().into_owned(),
                ],
            ),
        ];
        for (fraction, message, args) in steps {
            if cancel.is_cancelled() {
                return Err(AppError::Internal("cancelled".into()));
            }
            progress(fraction, message);
            self.run_uv(&args, cancel).await?;
        }
        let command = self.installed_command_unchecked();
        progress(0.97, "Checking the worker");
        let health = crate::worker::health(&command)
            .await
            .map_err(AppError::Worker)?;
        let marker = json!({
            "worker_version": health.worker_version,
            "python_version": health.python_version,
            "ml": ml,
            "installed_at": crate::db::now(),
        });
        std::fs::write(
            self.env_dir().join(COMPLETE_MARKER),
            serde_json::to_vec_pretty(&marker)?,
        )?;
        progress(1.0, "AI worker ready");
        Ok(marker)
    }

    fn installed_command_unchecked(&self) -> WorkerCommand {
        WorkerCommand {
            program: self
                .exe("reefchronicle-worker")
                .to_string_lossy()
                .into_owned(),
            args: vec![],
        }
    }

    async fn run_uv(
        &self,
        args: &[String],
        cancel: &tokio_util::sync::CancellationToken,
    ) -> AppResult<()> {
        let mut child = Command::new(&self.uv)
            .args(args)
            // Keep Python, the cache and the environment inside the library; never touch the
            // user's own Python or uv configuration.
            .env("UV_PYTHON_INSTALL_DIR", self.python_dir())
            .env("UV_CACHE_DIR", self.cache_dir())
            .env("UV_PYTHON_PREFERENCE", "only-managed")
            .env("UV_NO_CONFIG", "1")
            .env_remove("VIRTUAL_ENV")
            .env_remove("UV_INDEX_URL")
            .env_remove("UV_EXTRA_INDEX_URL")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| AppError::Worker(format!("failed to start uv: {e}")))?;
        let stderr = child.stderr.take().expect("piped");
        let collect = tokio::spawn(async move {
            let mut tail: Vec<String> = Vec::new();
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                log::info!("uv: {line}");
                tail.push(line);
                if tail.len() > 20 {
                    tail.remove(0);
                }
            }
            tail
        });
        let status = tokio::select! {
            s = child.wait() => s?,
            _ = cancel.cancelled() => {
                let _ = child.kill().await;
                return Err(AppError::Internal("cancelled".into()));
            }
        };
        let tail = collect.await.unwrap_or_default();
        if !status.success() {
            return Err(AppError::Worker(format!(
                "uv {} failed ({status}): {}",
                args.first().map(String::as_str).unwrap_or(""),
                tail.join("\n")
            )));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BundleStatus {
    pub bundled: bool,
    pub installed: bool,
    pub ml_installed: bool,
    pub update_available: bool,
    pub bundled_version: Option<String>,
    pub installed_version: Option<String>,
    pub env_dir: String,
}

/// `worker_setup` job: `{ "ml": bool }`.
pub struct SetupRunner;

impl JobRunner for SetupRunner {
    fn run<'a>(&'a self, ctx: JobContext) -> BoxFuture<'a, AppResult<Value>> {
        Box::pin(async move {
            let layout = layout()
                .ok_or_else(|| AppError::Worker("no packaged AI worker in this build".into()))?;
            let ml = ctx
                .job
                .params
                .get("ml")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let reporter = ctx.progress.clone();
            let progress = move |f: f64, msg: &str| reporter.report("setup", f, Some(msg));
            layout.install(ml, &progress, &ctx.cancel).await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout_in(dir: &Path) -> BundleLayout {
        BundleLayout {
            resources: dir.join("resources/worker"),
            uv: dir.join("bin/uv"),
            library: dir.join("library"),
        }
    }

    #[test]
    fn not_bundled_and_not_installed_by_default() {
        let dir = tempfile::tempdir().unwrap();
        let l = layout_in(dir.path());
        let st = l.status();
        assert!(!st.bundled && !st.installed && !st.ml_installed && !st.update_available);
        assert!(l.installed_command().is_none());
    }

    #[test]
    fn installed_only_after_the_completion_marker_and_versions_compare() {
        let dir = tempfile::tempdir().unwrap();
        let l = layout_in(dir.path());
        std::fs::create_dir_all(l.bin_dir()).unwrap();
        std::fs::write(l.exe("reefchronicle-worker"), b"#!/bin/sh\n").unwrap();
        assert!(
            l.installed_command().is_none(),
            "no marker: interrupted setup"
        );
        std::fs::write(
            l.env_dir().join(COMPLETE_MARKER),
            json!({ "worker_version": "0.2.0", "ml": true }).to_string(),
        )
        .unwrap();
        std::fs::create_dir_all(&l.resources).unwrap();
        std::fs::write(
            l.resources.join("manifest.json"),
            json!({ "worker_version": "0.3.0" }).to_string(),
        )
        .unwrap();
        let st = l.status();
        assert!(st.installed && st.ml_installed && st.update_available);
        assert_eq!(
            l.installed_command().unwrap().program,
            l.exe("reefchronicle-worker").to_string_lossy()
        );
    }

    /// Real setup with the developer's `uv` and resources built by
    /// `infra/scripts/package-worker.sh` (base dependencies only; downloads Python and wheels).
    #[tokio::test]
    #[ignore = "needs network and `sh infra/scripts/package-worker.sh` first"]
    async fn packaged_worker_installs_and_answers_health() {
        let dir = tempfile::tempdir().unwrap();
        // REEFCHRONICLE_TEST_APP_BUNDLE=<path to ReefChronicle.app> tests a built macOS bundle.
        let l = match std::env::var_os("REEFCHRONICLE_TEST_APP_BUNDLE") {
            Some(app) => {
                let contents = PathBuf::from(app).join("Contents");
                BundleLayout {
                    resources: contents.join("Resources/worker"),
                    uv: contents.join("MacOS/uv"),
                    library: dir.path().to_path_buf(),
                }
            }
            None => {
                let repo: PathBuf = [env!("CARGO_MANIFEST_DIR"), "..", "..", ".."]
                    .iter()
                    .collect();
                BundleLayout {
                    resources: repo.join("apps/desktop/src-tauri/resources/worker"),
                    uv: which_uv().expect("uv on PATH"),
                    library: dir.path().to_path_buf(),
                }
            }
        };
        assert!(l.bundled(), "run infra/scripts/package-worker.sh first");
        let seen = std::sync::Mutex::new(Vec::<String>::new());
        let progress = |_: f64, m: &str| seen.lock().unwrap().push(m.to_string());
        let marker = l
            .install(
                false,
                &progress,
                &tokio_util::sync::CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(marker["ml"], false);
        let st = l.status();
        assert!(st.installed && !st.update_available, "{st:?}");
        let health = crate::worker::health(&l.installed_command().unwrap())
            .await
            .unwrap();
        assert_eq!(health.status, "ok");
        assert!(seen.lock().unwrap().iter().any(|m| m.contains("ready")));
        // Python and the environment stay inside the library.
        assert!(l.python_dir().is_dir());
        assert!(l.env_dir().join(COMPLETE_MARKER).is_file());
    }

    /// The ML runtime (PyTorch etc.) installs from the hash-pinned export and imports.
    #[tokio::test]
    #[ignore = "downloads the ML runtime (hundreds of MB); needs package-worker.sh first"]
    async fn packaged_ml_runtime_installs_with_pinned_hashes() {
        let repo: PathBuf = [env!("CARGO_MANIFEST_DIR"), "..", "..", ".."]
            .iter()
            .collect();
        let dir = tempfile::tempdir().unwrap();
        let l = BundleLayout {
            resources: repo.join("apps/desktop/src-tauri/resources/worker"),
            uv: which_uv().expect("uv on PATH"),
            library: dir.path().to_path_buf(),
        };
        let marker = l
            .install(
                true,
                &|_, _| {},
                &tokio_util::sync::CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(marker["ml"], true);
        assert!(l.status().ml_installed);
        let out = std::process::Command::new(l.exe("python"))
            .args([
                "-c",
                "import torch, transformers, open_clip; print(torch.__version__)",
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn which_uv() -> Option<PathBuf> {
        std::env::var_os("PATH").and_then(|paths| {
            std::env::split_paths(&paths)
                .map(|p| p.join("uv"))
                .find(|p| p.is_file())
        })
    }
}
