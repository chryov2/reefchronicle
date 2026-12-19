//! Process-wide state managed by Tauri.

use std::sync::Arc;

use serde::Serialize;
use tokio::sync::RwLock;

use crate::db::Db;
use crate::jobs::JobManager;
use crate::media::ffmpeg::Ffmpeg;
use crate::paths::LibraryPaths;
use crate::worker_manager::WorkerManager;

pub struct AppState {
    pub db: Db,
    pub paths: LibraryPaths,
    /// `None` until FFmpeg has been located (or when it is missing).
    pub ffmpeg: Arc<RwLock<Option<Ffmpeg>>>,
    pub ffmpeg_error: Arc<RwLock<Option<String>>>,
    pub jobs: Arc<JobManager>,
    pub worker: Arc<WorkerManager>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FfmpegStatus {
    pub available: bool,
    pub ffmpeg_path: Option<String>,
    pub ffprobe_path: Option<String>,
    pub version: Option<String>,
    pub hw_encoder: Option<String>,
    pub error: Option<String>,
}

impl AppState {
    pub async fn ffmpeg_status(&self) -> FfmpegStatus {
        let ff = self.ffmpeg.read().await.clone();
        let error = self.ffmpeg_error.read().await.clone();
        match ff {
            Some(ff) => FfmpegStatus {
                available: true,
                ffmpeg_path: Some(ff.ffmpeg.to_string_lossy().into()),
                ffprobe_path: Some(ff.ffprobe.to_string_lossy().into()),
                version: ff.version.clone(),
                hw_encoder: ff.hw_encoder.clone(),
                error: None,
            },
            None => FfmpegStatus {
                available: false,
                ffmpeg_path: None,
                ffprobe_path: None,
                version: None,
                hw_encoder: None,
                error,
            },
        }
    }

    /// (Re)locates FFmpeg, e.g. after the user installed it or set the env override.
    pub async fn relocate_ffmpeg(&self) -> FfmpegStatus {
        match Ffmpeg::locate().await {
            Ok(ff) => {
                *self.ffmpeg.write().await = Some(ff);
                *self.ffmpeg_error.write().await = None;
            }
            Err(e) => {
                *self.ffmpeg.write().await = None;
                *self.ffmpeg_error.write().await = Some(e);
            }
        }
        self.ffmpeg_status().await
    }
}
