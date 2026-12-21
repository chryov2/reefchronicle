//! Tauri commands: the only surface the Svelte frontend can call. Every command returns small
//! JSON; large data (video, frames, masks) stays on disk and is referenced by path.

pub mod analysis;
pub mod annotations;
pub mod dives;
pub mod gdrive;
pub mod jobs;
pub mod library;
pub mod media;
pub mod passport;
pub mod reef;
pub mod research;
pub mod sync;
pub mod taxonomy;
pub mod telemetry;

use std::path::Path;

use tauri::{AppHandle, Manager};

/// Lets the webview load one local file through the `asset:` protocol (playback/thumbnails).
pub fn allow_asset(app: &AppHandle, path: &Path) {
    if let Err(e) = app.asset_protocol_scope().allow_file(path) {
        log::warn!("asset scope: {}: {e}", path.display());
    }
}

pub fn allow_asset_dir(app: &AppHandle, path: &Path) {
    if let Err(e) = app.asset_protocol_scope().allow_directory(path, true) {
        log::warn!("asset scope: {}: {e}", path.display());
    }
}
