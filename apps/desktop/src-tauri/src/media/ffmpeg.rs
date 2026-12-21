//! FFmpeg/ffprobe as external processes. Originals are only ever read; derived files are
//! written to the library. No frame data is ever returned to the caller.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::Serialize;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use super::probe::{ProbeSummary, summarize};
use crate::error::{AppError, AppResult};

pub const FFMPEG_ENV: &str = "REEFCHRONICLE_FFMPEG";
pub const FFPROBE_ENV: &str = "REEFCHRONICLE_FFPROBE";

/// Directories searched when the binaries are not on PATH (GUI apps on macOS get a minimal PATH).
const EXTRA_DIRS: &[&str] = &[
    "/opt/homebrew/bin",
    "/usr/local/bin",
    "/usr/bin",
    "/opt/local/bin",
    "C:\\ffmpeg\\bin",
];

#[derive(Debug, Clone, Serialize)]
pub struct Ffmpeg {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    pub version: Option<String>,
    /// Hardware H.264 encoder usable for proxies (e.g. `h264_videotoolbox`), if any.
    pub hw_encoder: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProxyResult {
    pub path: PathBuf,
    pub encoder: String,
}

impl Ffmpeg {
    /// Finds both binaries. Returns an error message suitable for showing in the UI.
    pub async fn locate() -> Result<Self, String> {
        let ffmpeg = find_binary("ffmpeg", FFMPEG_ENV).await?;
        let ffprobe = find_binary("ffprobe", FFPROBE_ENV).await?;
        let version = version_of(&ffmpeg).await;
        let mut me = Self {
            ffmpeg,
            ffprobe,
            version,
            hw_encoder: None,
        };
        me.hw_encoder = me.detect_hw_encoder().await;
        Ok(me)
    }

    pub async fn probe(&self, input: &Path) -> AppResult<(ProbeSummary, String)> {
        let output = Command::new(&self.ffprobe)
            .args([
                "-v",
                "error",
                "-print_format",
                "json",
                "-show_format",
                "-show_streams",
            ])
            .arg(input)
            .stdin(Stdio::null())
            .output()
            .await
            .map_err(|e| AppError::Ffmpeg(format!("failed to run ffprobe: {e}")))?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(AppError::Ffmpeg(format!(
                "ffprobe could not read {}: {}",
                input.display(),
                if err.is_empty() {
                    "unknown error".into()
                } else {
                    err
                }
            )));
        }
        let json = String::from_utf8_lossy(&output.stdout).into_owned();
        let summary = summarize(&json).map_err(AppError::Ffmpeg)?;
        Ok((summary, json))
    }

    /// One JPEG frame at `at_s`, scaled to `width` px wide.
    pub async fn thumbnail(
        &self,
        input: &Path,
        out: &Path,
        at_s: f64,
        width: u32,
    ) -> AppResult<()> {
        let mut cmd = self.base();
        cmd.args(["-ss", &format!("{at_s:.3}")])
            .arg("-i")
            .arg(input)
            .args([
                "-frames:v",
                "1",
                "-vf",
                &format!("scale={width}:-2"),
                "-q:v",
                "3",
                "-f",
                "image2",
            ])
            .arg(out);
        run(cmd, "thumbnail").await
    }

    /// JPEG of the normalized box `[x, y, w, h]` (padded 15%) of the frame at `at_s`.
    pub async fn crop_thumbnail(
        &self,
        input: &Path,
        out: &Path,
        at_s: f64,
        bbox: [f64; 4],
        width: u32,
    ) -> AppResult<()> {
        let pad = 0.15;
        let x = (bbox[0] - bbox[2] * pad).clamp(0.0, 1.0);
        let y = (bbox[1] - bbox[3] * pad).clamp(0.0, 1.0);
        let w = (bbox[2] * (1.0 + 2.0 * pad)).min(1.0 - x).max(0.01);
        let h = (bbox[3] * (1.0 + 2.0 * pad)).min(1.0 - y).max(0.01);
        let mut cmd = self.base();
        cmd.args(["-ss", &format!("{:.3}", at_s.max(0.0))])
            .arg("-i")
            .arg(input)
            .args([
                "-frames:v",
                "1",
                "-vf",
                &format!("crop=iw*{w:.4}:ih*{h:.4}:iw*{x:.4}:ih*{y:.4},scale='min({width},iw)':-2"),
                "-q:v",
                "3",
                "-f",
                "image2",
            ])
            .arg(out);
        run(cmd, "thumbnail").await
    }

    /// Still-image thumbnail (JPEG/PNG/HEIC sources).
    pub async fn image_thumbnail(&self, input: &Path, out: &Path, width: u32) -> AppResult<()> {
        let mut cmd = self.base();
        cmd.arg("-i")
            .arg(input)
            .args([
                "-frames:v",
                "1",
                "-vf",
                &format!("scale={width}:-2"),
                "-q:v",
                "3",
                "-f",
                "image2",
            ])
            .arg(out);
        run(cmd, "thumbnail").await
    }

    /// Decodes a small derived image (the filmstrip) to RGB24 at `width` px wide. Returns the
    /// pixels and the height. Only used for colour statistics, never sent over IPC.
    pub async fn decode_rgb(&self, input: &Path, width: u32) -> AppResult<(Vec<u8>, usize)> {
        let output = self
            .base()
            .arg("-i")
            .arg(input)
            .args([
                "-frames:v",
                "1",
                "-vf",
                &format!("scale={width}:-2"),
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgb24",
                "-",
            ])
            .stdin(Stdio::null())
            .output()
            .await
            .map_err(|e| AppError::Ffmpeg(format!("failed to run ffmpeg: {e}")))?;
        let row = width as usize * 3;
        if !output.status.success() || output.stdout.is_empty() || output.stdout.len() % row != 0 {
            return Err(AppError::Ffmpeg(format!(
                "could not decode {}: {}",
                input.display(),
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        let height = output.stdout.len() / row;
        Ok((output.stdout, height))
    }

    /// Filmstrip tile interval for a video, as used by [`Ffmpeg::filmstrip`].
    pub fn filmstrip_interval(duration_s: f64, frames: u32) -> f64 {
        (duration_s / frames.max(1) as f64).max(0.04)
    }

    /// A single wide JPEG with `frames` evenly spaced thumbnails for timeline scrubbing.
    pub async fn filmstrip(
        &self,
        input: &Path,
        out: &Path,
        duration_s: f64,
        frames: u32,
        width: u32,
    ) -> AppResult<()> {
        let frames = frames.max(1);
        let interval = Self::filmstrip_interval(duration_s, frames);
        let mut cmd = self.base();
        cmd.arg("-i")
            .arg(input)
            .args([
                "-vf",
                &format!("fps=1/{interval:.4},scale={width}:-2,tile={frames}x1"),
                "-frames:v",
                "1",
                "-q:v",
                "5",
                "-f",
                "image2",
            ])
            .arg(out);
        run(cmd, "filmstrip").await
    }

    /// 720p H.264 playback proxy with progress (0..1) and cooperative cancellation.
    /// Presentation timestamps are preserved, so proxy time equals original time.
    pub async fn proxy(
        &self,
        input: &Path,
        out: &Path,
        duration_s: Option<f64>,
        cancel: &CancellationToken,
        mut progress: impl FnMut(f64),
    ) -> AppResult<ProxyResult> {
        let mut encoders: Vec<String> = Vec::new();
        if let Some(hw) = &self.hw_encoder {
            encoders.push(hw.clone());
        }
        encoders.push("libx264".into());
        let mut last_err = None;
        for encoder in encoders {
            match self
                .proxy_with(input, out, duration_s, &encoder, cancel, &mut progress)
                .await
            {
                Ok(()) => {
                    return Ok(ProxyResult {
                        path: out.to_path_buf(),
                        encoder,
                    });
                }
                Err(AppError::Ffmpeg(msg)) if msg == "cancelled" => {
                    let _ = tokio::fs::remove_file(out).await;
                    return Err(AppError::Ffmpeg("cancelled".into()));
                }
                Err(e) => {
                    log::warn!("proxy encode with {encoder} failed: {e}");
                    let _ = tokio::fs::remove_file(out).await;
                    last_err = Some(e);
                }
            }
        }
        Err(last_err.unwrap_or_else(|| AppError::Ffmpeg("no encoder available".into())))
    }

    async fn proxy_with(
        &self,
        input: &Path,
        out: &Path,
        duration_s: Option<f64>,
        encoder: &str,
        cancel: &CancellationToken,
        progress: &mut impl FnMut(f64),
    ) -> AppResult<()> {
        let mut cmd = self.base();
        cmd.args(["-progress", "pipe:1", "-nostats"])
            .arg("-i")
            .arg(input)
            .args(["-map", "0:v:0", "-map", "0:a:0?", "-sn", "-dn"])
            .args(["-vf", "scale=-2:min(720\\,ih):flags=bicubic,format=yuv420p"])
            .args(["-c:v", encoder]);
        match encoder {
            "libx264" => {
                cmd.args(["-preset", "veryfast", "-crf", "23"]);
            }
            "h264_videotoolbox" => {
                cmd.args(["-b:v", "5M", "-allow_sw", "1", "-realtime", "0"]);
            }
            _ => {
                cmd.args(["-b:v", "5M"]);
            }
        }
        cmd.args([
            "-c:a",
            "aac",
            "-b:a",
            "128k",
            "-ac",
            "2",
            "-movflags",
            "+faststart",
            "-f",
            "mp4",
        ])
        .arg(out)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| AppError::Ffmpeg(format!("failed to start ffmpeg: {e}")))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AppError::Ffmpeg("no ffmpeg stdout".into()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| AppError::Ffmpeg("no ffmpeg stderr".into()))?;
        let stderr_task = tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            let mut tail: Vec<String> = Vec::new();
            while let Ok(Some(line)) = lines.next_line().await {
                tail.push(line);
                if tail.len() > 20 {
                    tail.remove(0);
                }
            }
            tail.join("\n")
        });

        let mut lines = BufReader::new(stdout).lines();
        let total_us = duration_s.map(|d| (d * 1_000_000.0).max(1.0));
        loop {
            tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = child.start_kill();
                    let _ = child.wait().await;
                    return Err(AppError::Ffmpeg("cancelled".into()));
                }
                line = lines.next_line() => {
                    match line {
                        Ok(Some(line)) => {
                            if let Some(v) = line.strip_prefix("out_time_us=").or_else(|| line.strip_prefix("out_time_ms="))
                                && let (Ok(us), Some(total)) = (v.trim().parse::<f64>(), total_us) {
                                progress((us / total).clamp(0.0, 0.999));
                            }
                        }
                        Ok(None) => break,
                        Err(e) => return Err(AppError::Ffmpeg(format!("ffmpeg output: {e}"))),
                    }
                }
            }
        }
        let status = child
            .wait()
            .await
            .map_err(|e| AppError::Ffmpeg(format!("ffmpeg: {e}")))?;
        let err_tail = stderr_task.await.unwrap_or_default();
        if !status.success() {
            return Err(AppError::Ffmpeg(format!(
                "ffmpeg proxy encode failed ({status}): {err_tail}"
            )));
        }
        progress(1.0);
        Ok(())
    }

    async fn detect_hw_encoder(&self) -> Option<String> {
        let output = Command::new(&self.ffmpeg)
            .args(["-hide_banner", "-encoders"])
            .stdin(Stdio::null())
            .output()
            .await
            .ok()?;
        let text = String::from_utf8_lossy(&output.stdout);
        let candidates: &[&str] = if cfg!(target_os = "macos") {
            &["h264_videotoolbox"]
        } else if cfg!(target_os = "windows") {
            &["h264_nvenc", "h264_qsv", "h264_amf"]
        } else {
            &["h264_nvenc", "h264_vaapi", "h264_qsv"]
        };
        candidates
            .iter()
            .find(|c| text.lines().any(|l| l.split_whitespace().nth(1) == Some(c)))
            .map(|c| c.to_string())
    }

    fn base(&self) -> Command {
        let mut cmd = Command::new(&self.ffmpeg);
        cmd.args(["-y", "-nostdin", "-hide_banner", "-loglevel", "error"])
            .stdin(Stdio::null())
            .kill_on_drop(true);
        cmd
    }
}

async fn run(mut cmd: Command, what: &str) -> AppResult<()> {
    let output = cmd
        .output()
        .await
        .map_err(|e| AppError::Ffmpeg(format!("failed to run ffmpeg for {what}: {e}")))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(AppError::Ffmpeg(format!("ffmpeg {what} failed: {err}")));
    }
    Ok(())
}

async fn find_binary(name: &str, env: &str) -> Result<PathBuf, String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(v) = std::env::var(env)
        && !v.trim().is_empty()
    {
        candidates.push(PathBuf::from(v.trim()));
    }
    candidates.push(PathBuf::from(name));
    for dir in EXTRA_DIRS {
        candidates.push(Path::new(dir).join(name));
    }
    for c in candidates {
        if Command::new(&c)
            .arg("-version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await
            .map(|s| s.success())
            .unwrap_or(false)
        {
            return Ok(c);
        }
    }
    Err(format!(
        "{name} was not found. Install FFmpeg (macOS: `brew install ffmpeg`) or set {env} to the binary path."
    ))
}

async fn version_of(bin: &Path) -> Option<String> {
    let out = Command::new(bin)
        .arg("-version")
        .stdin(Stdio::null())
        .output()
        .await
        .ok()?;
    let first = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()?
        .to_string();
    first
        .split_whitespace()
        .nth(2)
        .map(|v| v.to_string())
        .or(Some(first))
}

#[cfg(test)]
pub mod testutil {
    //! Synthesizes short test videos with FFmpeg (no real footage in git).
    use super::*;

    /// A 4-second 320x180 test clip with a moving box and a tone, at `path`.
    pub async fn synth_video(ff: &Ffmpeg, path: &Path, seconds: f64) -> AppResult<()> {
        let mut cmd = ff.base();
        cmd.args([
            "-f",
            "lavfi",
            "-i",
            &format!("testsrc2=size=320x180:rate=30:duration={seconds}"),
        ])
        .args([
            "-f",
            "lavfi",
            "-i",
            &format!("sine=frequency=440:duration={seconds}"),
        ])
        .args([
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ])
        .args(["-metadata", "creation_time=2027-07-14T03:21:09.000000Z"])
        .arg(path);
        run(cmd, "synth").await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn probe_thumbnail_filmstrip_and_proxy_on_synthetic_clip() {
        let ff = match Ffmpeg::locate().await {
            Ok(ff) => ff,
            Err(e) => {
                eprintln!("skipping: {e}");
                return;
            }
        };
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("synth.mp4");
        testutil::synth_video(&ff, &src, 3.0).await.unwrap();

        let (summary, json) = ff.probe(&src).await.unwrap();
        assert!(json.contains("streams"));
        assert_eq!((summary.width, summary.height), (Some(320), Some(180)));
        assert_eq!(summary.video_codec.as_deref(), Some("h264"));
        assert_eq!(summary.audio_codec.as_deref(), Some("aac"));
        assert!((summary.duration_s.unwrap() - 3.0).abs() < 0.3);
        assert_eq!(
            summary.recorded_at.as_deref(),
            Some("2027-07-14T03:21:09.000Z")
        );

        let thumb = dir.path().join("thumb.jpg");
        ff.thumbnail(&src, &thumb, 1.0, 160).await.unwrap();
        assert!(thumb.metadata().unwrap().len() > 500);

        let strip = dir.path().join("strip.jpg");
        ff.filmstrip(&src, &strip, 3.0, 6, 80).await.unwrap();
        assert!(strip.metadata().unwrap().len() > 500);

        let proxy = dir.path().join("proxy.mp4");
        let mut seen = Vec::new();
        let cancel = CancellationToken::new();
        let result = ff
            .proxy(&src, &proxy, Some(3.0), &cancel, |p| seen.push(p))
            .await
            .unwrap();
        assert!(proxy.metadata().unwrap().len() > 1000);
        assert_eq!(*seen.last().unwrap(), 1.0);
        let (p, _) = ff.probe(&proxy).await.unwrap();
        assert_eq!(p.height, Some(180)); // never upscaled
        assert_eq!(p.video_codec.as_deref(), Some("h264"));
        assert!(!result.encoder.is_empty());
    }

    #[tokio::test]
    async fn proxy_cancellation_removes_partial_output() {
        let ff = match Ffmpeg::locate().await {
            Ok(ff) => ff,
            Err(_) => return,
        };
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("synth.mp4");
        testutil::synth_video(&ff, &src, 2.0).await.unwrap();
        let proxy = dir.path().join("proxy.mp4");
        let cancel = CancellationToken::new();
        cancel.cancel();
        let err = ff
            .proxy(&src, &proxy, Some(2.0), &cancel, |_| {})
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "cancelled");
        assert!(!proxy.exists());
    }
}
