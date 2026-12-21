//! Local media handling: FFmpeg discovery, ffprobe metadata, streaming hashing, derived files.
//! Everything here reads original files directly from disk; nothing crosses Tauri IPC but
//! small JSON summaries and derived-file paths.

pub mod color;
pub mod ffmpeg;
pub mod hash;
pub mod probe;

pub const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "mov", "m4v", "mkv", "avi", "mts", "m2ts", "lrv", "360",
];
pub const IMAGE_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "heic", "heif", "webp", "tif", "tiff", "gpr", "dng",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Video,
    Image,
}

impl MediaKind {
    pub fn from_path(path: &std::path::Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        if VIDEO_EXTENSIONS.contains(&ext.as_str()) {
            Some(Self::Video)
        } else if IMAGE_EXTENSIONS.contains(&ext.as_str()) {
            Some(Self::Image)
        } else {
            None
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Video => "VIDEO",
            Self::Image => "IMAGE",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn classifies_by_extension() {
        assert_eq!(
            MediaKind::from_path(Path::new("/a/GX010001.MP4")),
            Some(MediaKind::Video)
        );
        assert_eq!(
            MediaKind::from_path(Path::new("/a/clip.mov")),
            Some(MediaKind::Video)
        );
        assert_eq!(
            MediaKind::from_path(Path::new("/a/still.JPG")),
            Some(MediaKind::Image)
        );
        assert_eq!(MediaKind::from_path(Path::new("/a/notes.txt")), None);
        assert_eq!(MediaKind::from_path(Path::new("/a/noext")), None);
    }
}
