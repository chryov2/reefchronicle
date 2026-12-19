//! `gdrive_import` job: stream a Google Drive video to the local library, then import it like a
//! local file (fingerprint, metadata, proxy). Processing never reads from Drive directly.

use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use super::{BoxFuture, JobContext, JobRunner};
use crate::commands::library::{ImportRequest, import_one};
use crate::error::{AppError, AppResult};
use crate::gdrive::{self, DriveFile, GoogleConfig};
use crate::state::AppState;

pub const KIND: &str = "gdrive_import";

pub struct GdriveImportRunner {
    pub app: AppHandle,
}

impl JobRunner for GdriveImportRunner {
    fn run<'a>(&'a self, ctx: JobContext) -> BoxFuture<'a, AppResult<Value>> {
        Box::pin(async move {
            let file: DriveFile =
                serde_json::from_value(ctx.job.params.get("file").cloned().unwrap_or(Value::Null))
                    .map_err(|e| AppError::Invalid(format!("invalid Drive file: {e}")))?;
            let dive_id = ctx
                .job
                .params
                .get("dive_id")
                .and_then(Value::as_str)
                .map(str::to_string);
            let cfg = GoogleConfig::from_env()?;
            let tokens = gdrive::ensure_fresh(&cfg, &ctx.paths.root).await?;
            let dest = ctx.paths.root.join("downloads").join("google-drive");
            let reporter = ctx.progress.clone();
            let name = file.name.clone();
            let path = gdrive::download(
                &cfg,
                &tokens.access_token,
                &file,
                &dest,
                &ctx.cancel,
                move |done, total| {
                    let p = total.map(|t| done as f64 / t.max(1) as f64).unwrap_or(0.0);
                    reporter.report("download", p * 0.99, Some(&format!("Downloading {name}")));
                },
            )
            .await?;
            let state = self.app.state::<AppState>();
            let request = ImportRequest {
                paths: vec![path.to_string_lossy().into()],
                dive_id: dive_id.clone(),
                source: Some("GOOGLE_DRIVE".into()),
                source_ref: Some(file.id.clone()),
            };
            let outcome = import_one(
                &self.app,
                &state,
                &request.paths[0],
                dive_id.as_deref(),
                &request,
            )
            .await;
            if outcome.status == "error" {
                return Err(AppError::Invalid(
                    outcome.message.unwrap_or_else(|| "import failed".into()),
                ));
            }
            if let Some(asset) = &outcome.asset {
                (ctx.emit)(
                    "media:update",
                    serde_json::to_value(asset).unwrap_or(Value::Null),
                );
            }
            Ok(json!({
                "local_path": path.to_string_lossy(),
                "status": outcome.status,
                "asset_id": outcome.asset.map(|a| a.id),
                "ingest_job_id": outcome.job_id,
            }))
        })
    }
}
