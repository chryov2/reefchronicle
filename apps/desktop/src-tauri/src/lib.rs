mod commands;
mod db;
mod error;
mod jobs;
mod media;
mod paths;
mod state;
mod telemetry;
mod worker;

use std::sync::Arc;

use tauri::{Emitter, Manager};
use tokio::sync::RwLock;

use crate::jobs::JobManager;
use crate::paths::LibraryPaths;
use crate::state::AppState;

/// Visibility levels, mirrored from `@reefchronicle/shared-types`.
pub const VISIBILITY_LEVELS: &[&str] = &[
    "PRIVATE",
    "ORGANIZATION_ONLY",
    "RESEARCH_ONLY",
    "PUBLIC_APPROXIMATE_LOCATION",
    "PUBLIC",
];

/// Spawns the local AI worker, performs a protocol `health` round-trip and shuts it down.
/// Only the small health payload crosses into the Svelte frontend.
#[tauri::command]
async fn worker_health() -> Result<worker::Health, String> {
    let command = worker::WorkerCommand::from_env()?;
    worker::health(&command).await
}

fn init_state(app: &tauri::AppHandle) -> Result<AppState, String> {
    let app_data = app.path().app_data_dir().ok();
    let paths = LibraryPaths::resolve(app_data)?;
    paths
        .ensure()
        .map_err(|e| format!("library dir {}: {e}", paths.root.display()))?;
    let db = db::Db::open(&paths.db_path()).map_err(|e| e.to_string())?;
    log::info!("library at {}", paths.root.display());

    let handle = app.clone();
    let emit: jobs::Emitter = Arc::new(move |name, payload| {
        if let Err(e) = handle.emit(name, payload) {
            log::warn!("emit {name}: {e}");
        }
    });
    let ffmpeg = Arc::new(RwLock::new(None));
    let manager = JobManager::new(db.clone(), paths.clone(), emit, 2);
    manager.register(
        jobs::ingest::KIND,
        Arc::new(jobs::ingest::IngestRunner {
            ffmpeg: ffmpeg.clone(),
        }),
    );
    Ok(AppState {
        db,
        paths,
        ffmpeg,
        ffmpeg_error: Arc::new(RwLock::new(None)),
        jobs: manager,
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }
            let state = init_state(app.handle()).map_err(std::io::Error::other)?;
            commands::library::allow_known_assets(app.handle(), &state);
            app.manage(state);

            // Locate FFmpeg and resume interrupted jobs without blocking the window.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<AppState>();
                let status = state.relocate_ffmpeg().await;
                if !status.available {
                    log::warn!("FFmpeg unavailable: {:?}", status.error);
                }
                let _ = handle.emit("ffmpeg:status", &status);
                match state.jobs.resume_unfinished() {
                    Ok(n) if n > 0 => log::info!("resumed {n} unfinished jobs"),
                    Ok(_) => {}
                    Err(e) => log::error!("resuming jobs: {e}"),
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            worker_health,
            commands::library::library_info,
            commands::library::relocate_ffmpeg,
            commands::library::scan_folder,
            commands::library::import_media,
            commands::library::get_settings,
            commands::library::set_setting,
            commands::dives::list_dives,
            commands::dives::get_dive,
            commands::dives::create_dive,
            commands::dives::update_dive,
            commands::dives::delete_dive,
            commands::dives::dive_provenance,
            commands::media::list_media,
            commands::media::get_media,
            commands::media::media_probe,
            commands::media::media_provenance,
            commands::media::assign_media_dive,
            commands::media::set_media_sharing,
            commands::media::remove_media,
            commands::media::relink_media,
            commands::media::verify_media_files,
            commands::media::regenerate_media,
            commands::media::keep_duplicate_media,
            commands::jobs::list_jobs,
            commands::jobs::jobs_for_subject,
            commands::jobs::cancel_job,
            commands::jobs::retry_job,
            commands::jobs::clear_finished_jobs,
            commands::telemetry::import_telemetry_file,
            commands::telemetry::extract_video_telemetry,
            commands::telemetry::list_telemetry,
            commands::telemetry::telemetry_profile,
            commands::telemetry::media_telemetry,
            commands::telemetry::set_telemetry_alignment,
            commands::telemetry::suggest_telemetry_alignment,
            commands::telemetry::apply_telemetry_to_dive,
            commands::telemetry::delete_telemetry,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ReefChronicle desktop");
}
