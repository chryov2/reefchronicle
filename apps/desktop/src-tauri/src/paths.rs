//! Local library layout.
//!
//! ```text
//! <root>/reefchronicle.sqlite          local database
//! <root>/derived/<asset_id>/           thumb.jpg, filmstrip.jpg, proxy.mp4
//! <root>/jobs/<job_id>/                AI worker workspaces (checkpoints, tracks, embeddings)
//! <root>/models/                       installed model weights (never in git)
//! <root>/telemetry/<stream_id>.json    imported dive-computer samples
//! ```
//!
//! `<root>` is `REEFCHRONICLE_LIBRARY_DIR` when set, otherwise the platform app-data directory.
//! Original videos are never copied here.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct LibraryPaths {
    pub root: PathBuf,
}

pub const LIBRARY_DIR_ENV: &str = "REEFCHRONICLE_LIBRARY_DIR";

impl LibraryPaths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Resolve the library root: env override first, then the app data dir.
    pub fn resolve(app_data_dir: Option<PathBuf>) -> Result<Self, String> {
        if let Ok(dir) = std::env::var(LIBRARY_DIR_ENV)
            && !dir.trim().is_empty()
        {
            return Ok(Self::new(dir.trim()));
        }
        app_data_dir
            .map(Self::new)
            .ok_or_else(|| "no app data directory available".to_string())
    }

    pub fn ensure(&self) -> std::io::Result<()> {
        for dir in [
            self.root.clone(),
            self.derived_dir(),
            self.jobs_dir(),
            self.models_dir(),
            self.telemetry_dir(),
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }

    pub fn db_path(&self) -> PathBuf {
        self.root.join("reefchronicle.sqlite")
    }
    pub fn derived_dir(&self) -> PathBuf {
        self.root.join("derived")
    }
    pub fn asset_dir(&self, asset_id: &str) -> PathBuf {
        self.derived_dir().join(asset_id)
    }
    pub fn jobs_dir(&self) -> PathBuf {
        self.root.join("jobs")
    }
    pub fn job_dir(&self, job_id: &str) -> PathBuf {
        self.jobs_dir().join(job_id)
    }
    pub fn models_dir(&self) -> PathBuf {
        self.root.join("models")
    }
    pub fn telemetry_dir(&self) -> PathBuf {
        self.root.join("telemetry")
    }
    pub fn is_inside(&self, path: &Path) -> bool {
        path.starts_with(&self.root)
    }
}

/// Test helper: links `link` to the directory `target` on every platform.
#[cfg(test)]
pub(crate) fn link_dir(target: &std::path::Path, link: std::path::PathBuf) -> std::io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    return std::os::windows::fs::symlink_dir(target, link);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_is_under_root() {
        let p = LibraryPaths::new("/tmp/lib");
        assert_eq!(p.db_path(), PathBuf::from("/tmp/lib/reefchronicle.sqlite"));
        assert_eq!(p.asset_dir("a1"), PathBuf::from("/tmp/lib/derived/a1"));
        assert_eq!(p.job_dir("j1"), PathBuf::from("/tmp/lib/jobs/j1"));
        assert!(p.is_inside(Path::new("/tmp/lib/derived/x")));
        assert!(!p.is_inside(Path::new("/Volumes/GoPro/x.mp4")));
    }
}
