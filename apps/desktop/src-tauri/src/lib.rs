mod analysis;
mod annotations;
mod commands;
mod db;
mod e2e_workflow;
mod error;
mod gdrive;
mod jobs;
mod lookalikes;
mod media;
mod passport;
mod paths;
mod reef;
mod rerun;
mod research;
mod state;
mod sync;
mod taxonomy;
mod telemetry;
mod worker;
mod worker_bundle;
mod worker_manager;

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

/// Whether this build carries the packaged AI worker and whether it is set up.
#[tauri::command]
fn worker_bundle_status() -> Option<worker_bundle::BundleStatus> {
    worker_bundle::layout().map(|l| l.status())
}

/// Starts the `worker_setup` job (explicit user action; downloads Python and dependencies).
#[tauri::command]
fn worker_setup(
    state: tauri::State<'_, AppState>,
    ml: bool,
) -> Result<db::models::Job, error::AppError> {
    if state
        .jobs
        .has_active_for("WORKER", "bundle", worker_bundle::SETUP_KIND)
    {
        return Err(error::AppError::Conflict(
            "AI worker setup is already running".into(),
        ));
    }
    state.jobs.enqueue(
        worker_bundle::SETUP_KIND,
        Some("WORKER"),
        Some("bundle"),
        serde_json::json!({ "ml": ml }),
    )
}

fn init_state(app: &tauri::AppHandle) -> Result<AppState, String> {
    let app_data = app.path().app_data_dir().ok();
    let paths = LibraryPaths::resolve(app_data)?;
    paths
        .ensure()
        .map_err(|e| format!("library dir {}: {e}", paths.root.display()))?;
    let db = db::Db::open(&paths.db_path()).map_err(|e| e.to_string())?;
    worker_bundle::init(app.path().resource_dir().ok(), &paths.root);
    log::info!("library at {}", paths.root.display());

    let handle = app.clone();
    let emit: jobs::Emitter = Arc::new(move |name, payload| {
        if let Err(e) = handle.emit(name, payload) {
            log::warn!("emit {name}: {e}");
        }
    });
    let ffmpeg = Arc::new(RwLock::new(None));
    let event_handle = app.clone();
    let worker = worker_manager::WorkerManager::new(
        paths.clone(),
        Arc::new(move |ev| {
            let _ = event_handle.emit("worker:event", ev);
        }),
    );
    let manager = JobManager::new(db.clone(), paths.clone(), emit, 2);
    let worker_runner: Arc<dyn jobs::JobRunner> = Arc::new(jobs::worker_jobs::WorkerJobRunner {
        worker: worker.clone(),
    });
    for kind in [
        jobs::worker_jobs::ANALYZE,
        jobs::worker_jobs::TRACK_OBJECT,
        jobs::worker_jobs::SEGMENT_POINT,
        jobs::worker_jobs::MODEL_INSTALL,
        jobs::worker_jobs::MATCH_CANDIDATES,
        jobs::worker_jobs::VALIDATE,
    ] {
        manager.register(kind, worker_runner.clone());
    }
    manager.register(
        jobs::reef_jobs::KIND,
        Arc::new(jobs::reef_jobs::ReefMatchRunner {
            worker: worker.clone(),
        }),
    );
    manager.register(
        jobs::gdrive_jobs::KIND,
        Arc::new(jobs::gdrive_jobs::GdriveImportRunner { app: app.clone() }),
    );
    manager.register(
        worker_bundle::SETUP_KIND,
        Arc::new(worker_bundle::SetupRunner),
    );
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
        worker,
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
            worker_bundle_status,
            worker_setup,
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
            commands::media::media_color_levels,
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
            commands::analysis::worker_status,
            commands::analysis::worker_health_live,
            commands::analysis::worker_hardware,
            commands::analysis::worker_models,
            commands::analysis::worker_adapters,
            commands::analysis::worker_restart,
            commands::analysis::install_model,
            commands::analysis::analyze_media,
            commands::analysis::track_object,
            commands::analysis::find_lookalikes,
            commands::analysis::apply_identification,
            commands::annotations::mark_frame,
            commands::annotations::list_media_notes,
            commands::annotations::add_media_note,
            commands::annotations::update_media_note,
            commands::annotations::delete_media_note,
            commands::analysis::analysis_runs,
            commands::analysis::list_encounters,
            commands::analysis::dive_encounters,
            commands::analysis::get_encounter,
            commands::analysis::list_tracks,
            commands::analysis::track_geometry,
            commands::analysis::review_identification,
            commands::analysis::identification_history,
            commands::analysis::encounter_reviews,
            commands::analysis::set_encounter_notes,
            commands::analysis::set_encounter_passport,
            commands::analysis::delete_encounter,
            commands::analysis::reclassify_encounter,
            commands::analysis::get_detection_categories,
            commands::analysis::set_detection_categories,
            commands::taxonomy::resolve_taxon,
            commands::taxonomy::taxon_profile,
            commands::taxonomy::biology_for_name,
            commands::taxonomy::search_taxa,
            commands::taxonomy::list_taxa,
            commands::taxonomy::bucket_list,
            commands::taxonomy::bucket_add,
            commands::taxonomy::bucket_achieve,
            commands::taxonomy::bucket_remove,
            commands::passport::passport,
            commands::sync::sync_status,
            commands::sync::sync_set_config,
            commands::sync::sync_login,
            commands::sync::sync_logout,
            commands::sync::sync_select_dive,
            commands::sync::sync_now,
            commands::sync::sync_conflicts,
            commands::sync::sync_resolve_conflict,
            commands::sync::sync_retry_failed,
            commands::sync::sync_preview,
            commands::sync::sync_shared_reef_entities,
            commands::sync::sync_dive_org,
            commands::sync::sync_set_dive_org,
            commands::sync::sync_memberships,
            commands::research::export_validation_dataset,
            commands::research::run_validation,
            commands::research::validation_runs,
            commands::research::validation_result,
            commands::gdrive::gdrive_status,
            commands::gdrive::gdrive_connect,
            commands::gdrive::gdrive_disconnect,
            commands::gdrive::gdrive_list,
            commands::gdrive::gdrive_import,
            commands::reef::list_projects,
            commands::reef::get_project,
            commands::reef::create_project,
            commands::reef::update_project,
            commands::reef::delete_project,
            commands::reef::project_impact,
            commands::reef::list_sites,
            commands::reef::create_site,
            commands::reef::update_site,
            commands::reef::delete_site,
            commands::reef::list_plots,
            commands::reef::create_plot,
            commands::reef::update_plot,
            commands::reef::delete_plot,
            commands::reef::list_surveys,
            commands::reef::create_survey,
            commands::reef::update_survey,
            commands::reef::list_reef_entities,
            commands::reef::get_reef_entity,
            commands::reef::create_reef_entity,
            commands::reef::update_reef_entity,
            commands::reef::reef_entity_history,
            commands::reef::observe_encounter,
            commands::reef::observation_for_encounter,
            commands::reef::update_observation,
            commands::reef::delete_observation,
            commands::reef::list_observations,
            commands::reef::find_matches,
            commands::reef::match_proposals,
            commands::reef::unverified_match_proposals,
            commands::reef::decide_match,
            commands::reef::offer_contributions,
            commands::reef::list_contributions,
            commands::reef::respond_to_contribution,
        ])
        .build(tauri::generate_context!())
        .expect("error while building ReefChronicle desktop")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { .. } = event {
                let worker = app.state::<AppState>().worker.clone();
                tauri::async_runtime::block_on(async move { worker.shutdown().await });
            }
        });
}
