mod worker;

/// Spawns the local AI worker, performs a protocol `health` round-trip and shuts it down.
/// Only the small health payload crosses into the Svelte frontend.
#[tauri::command]
async fn worker_health() -> Result<worker::Health, String> {
    let command = worker::WorkerCommand::from_env()?;
    worker::health(&command).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![worker_health])
        .run(tauri::generate_context!())
        .expect("error while running ReefChronicle desktop");
}
