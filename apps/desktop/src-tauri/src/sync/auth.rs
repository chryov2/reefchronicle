//! OAuth2/OIDC authorization-code + PKCE for the desktop (RFC 8252 loopback redirect).
//!
//! Provider-neutral: any issuer with a discovery document works. Locally the Go API's dev
//! issuer is used. Tokens are stored in `<library>/auth.json` with owner-only permissions and
//! never reach the webview; the UI only sees the signed-in user's summary.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::error::{AppError, AppResult};

pub const DEFAULT_CLIENT_ID: &str = "reefchronicle-desktop";
const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// Unix seconds.
    pub expires_at: i64,
    pub issuer: String,
    pub token_endpoint: String,
    pub client_id: String,
    /// `/me` response at login time (display only).
    pub user: Option<Value>,
}

impl Tokens {
    pub fn is_expired(&self, skew_s: i64) -> bool {
        chrono::Utc::now().timestamp() + skew_s >= self.expires_at
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Discovery {
    pub authorization_endpoint: String,
    pub token_endpoint: String,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
}

pub fn token_path(root: &Path) -> PathBuf {
    root.join("auth.json")
}

pub fn load(root: &Path) -> Option<Tokens> {
    let raw = std::fs::read(token_path(root)).ok()?;
    serde_json::from_slice(&raw).ok()
}

pub fn save(root: &Path, tokens: &Tokens) -> AppResult<()> {
    let path = token_path(root);
    std::fs::write(&path, serde_json::to_vec_pretty(tokens)?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

pub fn clear(root: &Path) -> AppResult<()> {
    let path = token_path(root);
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

// ── PKCE helpers ─────────────────────────────────────────────────────────────

pub fn base64url(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(A[(n >> 18) as usize & 63] as char);
        out.push(A[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(A[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(A[n as usize & 63] as char);
        }
    }
    out
}

fn random_token() -> String {
    let mut bytes = Vec::with_capacity(32);
    bytes.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
    bytes.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
    base64url(&bytes)
}

pub fn challenge(verifier: &str) -> String {
    base64url(&Sha256::digest(verifier.as_bytes()))
}

pub fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn query_param(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key).then(|| percent_decode(v))
    })
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
                out.push(b'%');
            }
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ── Flow ─────────────────────────────────────────────────────────────────────

fn http() -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| AppError::internal(format!("http client: {e}")))
}

pub async fn discover(issuer: &str) -> AppResult<Discovery> {
    let url = format!(
        "{}/.well-known/openid-configuration",
        issuer.trim_end_matches('/')
    );
    http()?
        .get(&url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| AppError::Invalid(format!("cannot reach the sign-in server ({url}): {e}")))?
        .json()
        .await
        .map_err(|e| AppError::Invalid(format!("invalid discovery document: {e}")))
}

/// A started login: the URL to open in the system browser and the pending listener.
pub struct PendingLogin {
    pub authorize_url: String,
    listener: TcpListener,
    redirect_uri: String,
    verifier: String,
    state: String,
    issuer: String,
    token_endpoint: String,
    client_id: String,
}

pub async fn start_login(
    issuer: &str,
    client_id: &str,
    login_hint: Option<&str>,
) -> AppResult<PendingLogin> {
    let d = discover(issuer).await?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");
    let verifier = random_token();
    let state = random_token();
    let mut url = format!(
        "{}?response_type=code&client_id={}&redirect_uri={}&scope={}&state={}&code_challenge={}&code_challenge_method=S256",
        d.authorization_endpoint,
        urlencode(client_id),
        urlencode(&redirect_uri),
        urlencode("openid profile email offline_access"),
        urlencode(&state),
        challenge(&verifier)
    );
    if let Some(h) = login_hint {
        // The dev issuer accepts `user=` to pick a persona; real issuers ignore it.
        url.push_str(&format!(
            "&login_hint={}&user={}",
            urlencode(h),
            urlencode(h)
        ));
    }
    Ok(PendingLogin {
        authorize_url: url,
        listener,
        redirect_uri,
        verifier,
        state,
        issuer: issuer.to_string(),
        token_endpoint: d.token_endpoint,
        client_id: client_id.to_string(),
    })
}

impl PendingLogin {
    /// Waits for the browser to hit the loopback redirect, then exchanges the code.
    pub async fn finish(self) -> AppResult<Tokens> {
        let (mut socket, _) = tokio::time::timeout(LOGIN_TIMEOUT, self.listener.accept())
            .await
            .map_err(|_| AppError::Invalid("sign-in timed out".into()))??;
        let mut buf = vec![0u8; 8192];
        let n = socket.read(&mut buf).await?;
        let request = String::from_utf8_lossy(&buf[..n]).to_string();
        let target = request
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .unwrap_or("")
            .to_string();
        let query = target.split_once('?').map(|(_, q)| q).unwrap_or("");
        let code = query_param(query, "code");
        let state = query_param(query, "state");
        let error = query_param(query, "error");
        let ok = code.is_some() && state.as_deref() == Some(self.state.as_str());
        let body = if ok {
            "<h2>Signed in to ReefChronicle</h2><p>You can close this tab and return to the app.</p>"
        } else {
            "<h2>Sign-in failed</h2><p>Return to ReefChronicle and try again.</p>"
        };
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = socket.write_all(response.as_bytes()).await;
        let _ = socket.shutdown().await;
        if let Some(e) = error {
            return Err(AppError::Invalid(format!("sign-in was refused: {e}")));
        }
        if state.as_deref() != Some(self.state.as_str()) {
            return Err(AppError::Invalid(
                "sign-in state mismatch (possible CSRF); try again".into(),
            ));
        }
        let code =
            code.ok_or_else(|| AppError::Invalid("no authorization code returned".into()))?;
        exchange(
            &self.token_endpoint,
            &self.client_id,
            &self.redirect_uri,
            &code,
            &self.verifier,
            &self.issuer,
        )
        .await
    }
}

async fn exchange(
    token_endpoint: &str,
    client_id: &str,
    redirect_uri: &str,
    code: &str,
    verifier: &str,
    issuer: &str,
) -> AppResult<Tokens> {
    let form = format!(
        "grant_type=authorization_code&code={}&redirect_uri={}&client_id={}&code_verifier={}",
        urlencode(code),
        urlencode(redirect_uri),
        urlencode(client_id),
        urlencode(verifier)
    );
    let resp = http()?
        .post(token_endpoint)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form)
        .send()
        .await
        .map_err(|e| AppError::Invalid(format!("token exchange failed: {e}")))?;
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(AppError::Invalid(format!(
            "token exchange failed ({status}): {text}"
        )));
    }
    let t: TokenResponse = resp
        .json()
        .await
        .map_err(|e| AppError::Invalid(format!("invalid token response: {e}")))?;
    Ok(Tokens {
        access_token: t.access_token,
        refresh_token: t.refresh_token,
        expires_at: chrono::Utc::now().timestamp() + t.expires_in.unwrap_or(900),
        issuer: issuer.to_string(),
        token_endpoint: token_endpoint.to_string(),
        client_id: client_id.to_string(),
        user: None,
    })
}

pub async fn refresh(tokens: &Tokens) -> AppResult<Tokens> {
    let rt = tokens
        .refresh_token
        .as_deref()
        .ok_or_else(|| AppError::Invalid("session expired; sign in again".into()))?;
    let form = format!(
        "grant_type=refresh_token&refresh_token={}&client_id={}",
        urlencode(rt),
        urlencode(&tokens.client_id)
    );
    let resp = http()?
        .post(&tokens.token_endpoint)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form)
        .send()
        .await
        .map_err(|e| AppError::Invalid(format!("token refresh failed: {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::Invalid("session expired; sign in again".into()));
    }
    let t: TokenResponse = resp
        .json()
        .await
        .map_err(|e| AppError::Invalid(format!("invalid token response: {e}")))?;
    Ok(Tokens {
        access_token: t.access_token,
        refresh_token: t.refresh_token.or_else(|| tokens.refresh_token.clone()),
        expires_at: chrono::Utc::now().timestamp() + t.expires_in.unwrap_or(900),
        ..tokens.clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_matches_rfc7636_example() {
        // RFC 7636 appendix B.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            challenge(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert_eq!(base64url(b"f"), "Zg");
        assert_eq!(base64url(b"fo"), "Zm8");
        assert_eq!(base64url(b"foo"), "Zm9v");
        assert_eq!(random_token().len(), 43);
    }

    #[test]
    fn parses_callback_query() {
        let q = "code=abc%2Fdef&state=xyz";
        assert_eq!(query_param(q, "code").as_deref(), Some("abc/def"));
        assert_eq!(query_param(q, "state").as_deref(), Some("xyz"));
        assert_eq!(query_param(q, "error"), None);
    }

    #[test]
    fn token_file_round_trip_with_private_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let t = Tokens {
            access_token: "a".into(),
            refresh_token: Some("r".into()),
            expires_at: 0,
            issuer: "http://x".into(),
            token_endpoint: "http://x/token".into(),
            client_id: DEFAULT_CLIENT_ID.into(),
            user: None,
        };
        save(dir.path(), &t).unwrap();
        assert_eq!(load(dir.path()), Some(t.clone()));
        assert!(t.is_expired(0));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(token_path(dir.path()))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        clear(dir.path()).unwrap();
        assert_eq!(load(dir.path()), None);
    }
}
