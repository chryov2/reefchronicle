//! Google Drive import: sign in (installed-app OAuth with PKCE, loopback redirect), list videos,
//! download them **to the local computer**, then import like any local file. Drive is only a
//! source; processing always happens on the downloaded copy.
//!
//! Credentials: Google requires an OAuth client of type "Desktop app". Set
//! `REEFCHRONICLE_GOOGLE_CLIENT_ID` and `REEFCHRONICLE_GOOGLE_CLIENT_SECRET` (Google treats the
//! desktop secret as non-confidential). Without them every command returns a clear
//! "not configured" error and local import keeps working. See docs/setup/google-drive.md.
//!
//! Downloads stream to disk in chunks, never buffering whole multi-gigabyte files in memory,
//! and land in a `.part` file that is renamed only when complete.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

use crate::error::{AppError, AppResult};
use crate::sync::auth;

pub const CLIENT_ID_ENV: &str = "REEFCHRONICLE_GOOGLE_CLIENT_ID";
pub const CLIENT_SECRET_ENV: &str = "REEFCHRONICLE_GOOGLE_CLIENT_SECRET";
pub const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
pub const API_BASE: &str = "https://www.googleapis.com";
/// Read-only access to file contents and metadata.
pub const SCOPE: &str = "https://www.googleapis.com/auth/drive.readonly";

#[derive(Debug, Clone)]
pub struct GoogleConfig {
    pub client_id: String,
    pub client_secret: Option<String>,
    pub auth_url: String,
    pub token_url: String,
    pub api_base: String,
}

impl GoogleConfig {
    pub fn from_env() -> AppResult<Self> {
        let client_id = std::env::var(CLIENT_ID_ENV)
            .ok()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| {
                AppError::Invalid(format!(
                    "Google Drive import is not configured. Set {CLIENT_ID_ENV} (and {CLIENT_SECRET_ENV}) to a Google OAuth \"Desktop app\" client; see docs/setup/google-drive.md. Local file import works without it."
                ))
            })?;
        Ok(Self {
            client_id,
            client_secret: std::env::var(CLIENT_SECRET_ENV)
                .ok()
                .filter(|s| !s.is_empty()),
            auth_url: AUTH_URL.into(),
            token_url: TOKEN_URL.into(),
            api_base: API_BASE.into(),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DriveFile {
    pub id: String,
    pub name: String,
    #[serde(rename = "mimeType", default)]
    pub mime_type: String,
    /// Drive returns sizes as strings.
    #[serde(default, deserialize_with = "de_size")]
    pub size: Option<u64>,
    #[serde(rename = "modifiedTime", default)]
    pub modified_time: Option<String>,
    #[serde(rename = "md5Checksum", default)]
    pub md5_checksum: Option<String>,
}

fn de_size<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    let v = Option::<serde_json::Value>::deserialize(d)?;
    Ok(match v {
        Some(serde_json::Value::String(s)) => s.parse().ok(),
        Some(serde_json::Value::Number(n)) => n.as_u64(),
        _ => None,
    })
}

#[derive(Debug, Deserialize)]
struct FileList {
    #[serde(default)]
    files: Vec<DriveFile>,
    #[serde(rename = "nextPageToken")]
    next_page_token: Option<String>,
}

pub fn token_path(root: &Path) -> PathBuf {
    root.join("google-drive.json")
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GoogleTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: i64,
}

pub fn load_tokens(root: &Path) -> Option<GoogleTokens> {
    serde_json::from_slice(&std::fs::read(token_path(root)).ok()?).ok()
}

pub fn save_tokens(root: &Path, t: &GoogleTokens) -> AppResult<()> {
    let p = token_path(root);
    std::fs::write(&p, serde_json::to_vec(t)?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

fn http() -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| AppError::internal(format!("http client: {e}")))
}

/// Builds the authorization URL and waits on a loopback listener (same flow as server sign-in).
pub async fn login(
    cfg: &GoogleConfig,
    open: impl FnOnce(&str) -> AppResult<()>,
) -> AppResult<GoogleTokens> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let redirect = format!("http://127.0.0.1:{port}");
    let verifier = auth::base64url(uuid::Uuid::new_v4().as_bytes())
        + &auth::base64url(uuid::Uuid::new_v4().as_bytes());
    let state = auth::base64url(uuid::Uuid::new_v4().as_bytes());
    let url = format!(
        "{}?client_id={}&redirect_uri={}&response_type=code&scope={}&code_challenge={}&code_challenge_method=S256&state={}&access_type=offline&prompt=consent",
        cfg.auth_url,
        auth::urlencode(&cfg.client_id),
        auth::urlencode(&redirect),
        auth::urlencode(SCOPE),
        auth::challenge(&verifier),
        state
    );
    open(&url)?;
    let (mut sock, _) = tokio::time::timeout(Duration::from_secs(300), listener.accept())
        .await
        .map_err(|_| AppError::Invalid("Google sign-in timed out".into()))??;
    let mut buf = vec![0u8; 8192];
    let n = tokio::io::AsyncReadExt::read(&mut sock, &mut buf).await?;
    let req = String::from_utf8_lossy(&buf[..n]).to_string();
    let target = req.split_whitespace().nth(1).unwrap_or("").to_string();
    let query = target
        .split_once('?')
        .map(|(_, q)| q.to_string())
        .unwrap_or_default();
    let get = |k: &str| {
        query.split('&').find_map(|kv| {
            let (a, b) = kv.split_once('=')?;
            (a == k).then(|| b.replace("%2F", "/"))
        })
    };
    let body = "<h2>Google Drive connected</h2><p>Return to ReefChronicle.</p>";
    let _ = sock
        .write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes())
        .await;
    if get("state").as_deref() != Some(state.as_str()) {
        return Err(AppError::Invalid("Google sign-in state mismatch".into()));
    }
    let code =
        get("code").ok_or_else(|| AppError::Invalid("Google sign-in was cancelled".into()))?;
    let mut form = vec![
        ("grant_type", "authorization_code".to_string()),
        ("code", code),
        ("redirect_uri", redirect),
        ("client_id", cfg.client_id.clone()),
        ("code_verifier", verifier),
    ];
    if let Some(s) = &cfg.client_secret {
        form.push(("client_secret", s.clone()));
    }
    token_request(&cfg.token_url, &form, None).await
}

async fn token_request(
    url: &str,
    form: &[(&str, String)],
    previous_refresh: Option<String>,
) -> AppResult<GoogleTokens> {
    let body = form
        .iter()
        .map(|(k, v)| format!("{k}={}", auth::urlencode(v)))
        .collect::<Vec<_>>()
        .join("&");
    let resp = http()?
        .post(url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .map_err(|e| AppError::Invalid(format!("Google token request failed: {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        return Err(AppError::Invalid(format!(
            "Google token request failed ({status}): {}",
            resp.text().await.unwrap_or_default()
        )));
    }
    #[derive(Deserialize)]
    struct T {
        access_token: String,
        refresh_token: Option<String>,
        expires_in: Option<i64>,
    }
    let t: T = resp
        .json()
        .await
        .map_err(|e| AppError::Invalid(format!("Google token response: {e}")))?;
    Ok(GoogleTokens {
        access_token: t.access_token,
        refresh_token: t.refresh_token.or(previous_refresh),
        expires_at: chrono::Utc::now().timestamp() + t.expires_in.unwrap_or(3600),
    })
}

pub async fn ensure_fresh(cfg: &GoogleConfig, root: &Path) -> AppResult<GoogleTokens> {
    let t =
        load_tokens(root).ok_or_else(|| AppError::Invalid("connect Google Drive first".into()))?;
    if chrono::Utc::now().timestamp() + 60 < t.expires_at {
        return Ok(t);
    }
    let rt = t
        .refresh_token
        .clone()
        .ok_or_else(|| AppError::Invalid("Google session expired; connect again".into()))?;
    let mut form = vec![
        ("grant_type", "refresh_token".to_string()),
        ("refresh_token", rt.clone()),
        ("client_id", cfg.client_id.clone()),
    ];
    if let Some(s) = &cfg.client_secret {
        form.push(("client_secret", s.clone()));
    }
    let fresh = token_request(&cfg.token_url, &form, Some(rt)).await?;
    save_tokens(root, &fresh)?;
    Ok(fresh)
}

/// Lists video files (optionally inside a folder or matching a name fragment).
pub async fn list_videos(
    cfg: &GoogleConfig,
    token: &str,
    folder_id: Option<&str>,
    name: Option<&str>,
) -> AppResult<Vec<DriveFile>> {
    let mut q = vec![
        "trashed = false".to_string(),
        "mimeType contains 'video/'".to_string(),
    ];
    if let Some(f) = folder_id {
        q.push(format!("'{}' in parents", f.replace('\'', "")));
    }
    if let Some(n) = name.filter(|n| !n.trim().is_empty()) {
        q.push(format!("name contains '{}'", n.replace('\'', "")));
    }
    let query = q.join(" and ");
    let mut out = Vec::new();
    let mut page: Option<String> = None;
    loop {
        let mut url = format!(
            "{}/drive/v3/files?q={}&fields={}&pageSize=100&orderBy=modifiedTime%20desc",
            cfg.api_base,
            auth::urlencode(&query),
            auth::urlencode("nextPageToken,files(id,name,mimeType,size,modifiedTime,md5Checksum)")
        );
        if let Some(p) = &page {
            url.push_str(&format!("&pageToken={}", auth::urlencode(p)));
        }
        let resp = http()?
            .get(&url)
            .bearer_auth(token)
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| AppError::Invalid(format!("Google Drive is unreachable: {e}")))?;
        if !resp.status().is_success() {
            return Err(AppError::Invalid(format!(
                "Google Drive list failed: {}",
                resp.status()
            )));
        }
        let list: FileList = resp
            .json()
            .await
            .map_err(|e| AppError::Invalid(format!("Google Drive response: {e}")))?;
        out.extend(list.files);
        match list.next_page_token {
            Some(t) if out.len() < 1000 => page = Some(t),
            _ => break,
        }
    }
    Ok(out)
}

fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_start_matches('.').to_string();
    if trimmed.is_empty() {
        "drive-video.mp4".into()
    } else {
        trimmed
    }
}

/// Streams one Drive file to `dest_dir`, reporting `(bytes_done, bytes_total)`.
/// Returns the final local path. Resumes nothing on purpose: a failed or cancelled transfer
/// deletes its `.part` file so no truncated video is ever imported.
pub async fn download(
    cfg: &GoogleConfig,
    token: &str,
    file: &DriveFile,
    dest_dir: &Path,
    cancel: &CancellationToken,
    mut progress: impl FnMut(u64, Option<u64>),
) -> AppResult<PathBuf> {
    tokio::fs::create_dir_all(dest_dir).await?;
    let mut final_path = dest_dir.join(safe_name(&file.name));
    if final_path.exists() {
        let stem = final_path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let ext = final_path
            .extension()
            .map(|s| format!(".{}", s.to_string_lossy()))
            .unwrap_or_default();
        final_path = dest_dir.join(format!("{stem}-{}{ext}", &file.id[..file.id.len().min(8)]));
    }
    let part = final_path.with_extension("part");
    let url = format!(
        "{}/drive/v3/files/{}?alt=media",
        cfg.api_base,
        auth::urlencode(&file.id)
    );
    let mut resp = http()?
        .get(&url)
        .bearer_auth(token)
        .send()
        .await
        .map_err(|e| AppError::Invalid(format!("download failed: {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::Invalid(format!(
            "download of {} failed: {}",
            file.name,
            resp.status()
        )));
    }
    let total = resp.content_length().or(file.size);
    let mut out = tokio::fs::File::create(&part).await?;
    let mut done: u64 = 0;
    let result: AppResult<()> = async {
        loop {
            tokio::select! {
                _ = cancel.cancelled() => return Err(AppError::internal("cancelled")),
                chunk = resp.chunk() => {
                    match chunk.map_err(|e| AppError::Invalid(format!("download interrupted: {e}")))? {
                        Some(bytes) => {
                            out.write_all(&bytes).await?;
                            done += bytes.len() as u64;
                            progress(done, total);
                        }
                        None => break,
                    }
                }
            }
        }
        out.flush().await?;
        out.sync_all().await?;
        if let Some(t) = total
            && t != done
        {
            return Err(AppError::Invalid(format!("download incomplete: {done} of {t} bytes")));
        }
        Ok(())
    }
    .await;
    drop(out);
    if let Err(e) = result {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(e);
    }
    tokio::fs::rename(&part, &final_path).await?;
    Ok(final_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;
    use tokio::net::TcpListener;

    /// Minimal fake Drive: answers files.list and alt=media with a 3 MB body.
    async fn fake_drive() -> (String, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut s, _)) = listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 8192];
                    let n = s.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    let authorized = req.contains("Bearer good-token");
                    let (status, body): (&str, Vec<u8>) = if !authorized {
                        ("401 Unauthorized", b"{}".to_vec())
                    } else if req.contains("alt=media") {
                        ("200 OK", vec![42u8; 3 * 1024 * 1024])
                    } else {
                        ("200 OK", br#"{"files":[{"id":"abc123","name":"GX010007.MP4","mimeType":"video/mp4","size":"3145728","modifiedTime":"2027-07-14T05:00:00Z"}]}"#.to_vec())
                    };
                    let head = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = s.write_all(head.as_bytes()).await;
                    let _ = s.write_all(&body).await;
                });
            }
        });
        (base, handle)
    }

    fn cfg(base: &str) -> GoogleConfig {
        GoogleConfig {
            client_id: "test".into(),
            client_secret: None,
            auth_url: format!("{base}/auth"),
            token_url: format!("{base}/token"),
            api_base: base.into(),
        }
    }

    #[tokio::test]
    async fn lists_and_streams_a_file_to_disk() {
        let (base, server) = fake_drive().await;
        let c = cfg(&base);
        let files = list_videos(&c, "good-token", Some("folder1"), None)
            .await
            .unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].size, Some(3 * 1024 * 1024));
        let dir = tempfile::tempdir().unwrap();
        let mut calls = 0;
        let path = download(
            &c,
            "good-token",
            &files[0],
            dir.path(),
            &CancellationToken::new(),
            |_, t| {
                calls += 1;
                assert_eq!(t, Some(3 * 1024 * 1024));
            },
        )
        .await
        .unwrap();
        assert_eq!(path.file_name().unwrap(), "GX010007.MP4");
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 3 * 1024 * 1024);
        assert!(calls > 1, "progress reported in chunks");
        assert!(!path.with_extension("part").exists());
        // A second download of the same name does not overwrite the first.
        let again = download(
            &c,
            "good-token",
            &files[0],
            dir.path(),
            &CancellationToken::new(),
            |_, _| {},
        )
        .await
        .unwrap();
        assert_ne!(again, path);
        server.abort();
    }

    #[tokio::test]
    async fn bad_tokens_and_cancellation_leave_no_partial_files() {
        let (base, server) = fake_drive().await;
        let c = cfg(&base);
        assert!(list_videos(&c, "bad", None, None).await.is_err());
        let dir = tempfile::tempdir().unwrap();
        let file = DriveFile {
            id: "abc123".into(),
            name: "x.mp4".into(),
            mime_type: "video/mp4".into(),
            size: None,
            modified_time: None,
            md5_checksum: None,
        };
        let cancel = CancellationToken::new();
        cancel.cancel();
        assert!(
            download(&c, "good-token", &file, dir.path(), &cancel, |_, _| {})
                .await
                .is_err()
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        server.abort();
    }

    #[test]
    fn unconfigured_is_a_clear_error_and_names_are_sanitized() {
        // SAFETY: test-only.
        unsafe { std::env::remove_var(CLIENT_ID_ENV) };
        let err = GoogleConfig::from_env().unwrap_err().to_string();
        assert!(err.contains("not configured") && err.contains("docs/setup/google-drive.md"));
        assert_eq!(safe_name("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(safe_name("Dive 1 / turtle?.mp4"), "Dive 1 _ turtle_.mp4");
        assert_eq!(safe_name("..."), "drive-video.mp4");
    }
}
