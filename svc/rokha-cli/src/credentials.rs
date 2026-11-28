use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// `ROKHA_TOKEN` in the environment signs the CLI in without a credentials
/// file (CI, containers, a second account in one shell). It wins over the file.
pub const TOKEN_ENV: &str = "ROKHA_TOKEN";

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Credentials {
    pub jwt: String,
    pub identity: Identity,
    pub saved_at: i64,
    pub base_url: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Identity {
    pub user_id: String,
    pub identity: String,
    pub auth_method: String,
    pub tier: String,
}

/// What the token SAYS (unverified: display and routing only; the server is
/// the only authority on whether it is valid).
#[derive(Debug, Deserialize, Default)]
pub struct JwtPayloadDisplay {
    #[serde(default)]
    pub exp: i64,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub sub: String,
    #[serde(default)]
    pub wallet: String,
    #[serde(default)]
    pub tier: String,
    #[serde(default)]
    pub auth_method: String,
    #[serde(default)]
    pub identity: String,
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl Credentials {
    pub fn claims(&self) -> Option<JwtPayloadDisplay> {
        decode_payload(&self.jwt)
    }

    /// Seconds until the token expires (negative = expired). None = unreadable.
    pub fn expires_in(&self) -> Option<i64> {
        self.claims().filter(|c| c.exp > 0).map(|c| c.exp - now())
    }

    pub fn expired(&self) -> bool {
        self.expires_in().map(|s| s <= 0).unwrap_or(false)
    }

    /// The owner scope the server keys this account's own records on: the
    /// wallet when the sign-in has one, else `user:<id>` (Google sign-ins
    /// carry an empty wallet claim).
    pub fn owner_scope(&self) -> String {
        match self.claims() {
            Some(c) if !c.wallet.is_empty() => c.wallet,
            Some(c) if !c.sub.is_empty() => format!("user:{}", c.sub),
            _ => format!("user:{}", self.identity.user_id),
        }
    }

    pub fn from_env() -> bool {
        std::env::var(TOKEN_ENV)
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
    }
}

pub fn rokha_home() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".rokha")
}

pub fn credentials_path() -> PathBuf {
    rokha_home().join("credentials")
}

pub fn anon_session_path() -> PathBuf {
    rokha_home().join("anon_session")
}

/// The sign-in in force: `ROKHA_TOKEN` first, then `~/.rokha/credentials`.
pub fn load() -> Option<Credentials> {
    if let Ok(tok) = std::env::var(TOKEN_ENV) {
        let tok = tok.trim().to_string();
        if !tok.is_empty() {
            let c = decode_payload(&tok).unwrap_or_default();
            let ident = if !c.identity.is_empty() {
                c.identity.clone()
            } else if !c.wallet.is_empty() {
                c.wallet.clone()
            } else {
                c.sub.clone()
            };
            return Some(Credentials {
                identity: Identity {
                    user_id: c.sub,
                    identity: ident,
                    auth_method: if c.auth_method.is_empty() {
                        "token".into()
                    } else {
                        c.auth_method
                    },
                    tier: c.tier,
                },
                jwt: tok,
                saved_at: 0,
                base_url: String::new(),
            });
        }
    }
    let body = std::fs::read_to_string(credentials_path()).ok()?;
    serde_json::from_str(&body).ok()
}

pub fn save(creds: &Credentials) -> std::io::Result<()> {
    std::fs::create_dir_all(rokha_home())?;
    let body = serde_json::to_string_pretty(creds).map_err(std::io::Error::other)?;
    // Created owner-only from the start: never a moment where the token is
    // world-readable.
    write_private(&credentials_path(), body.as_bytes())
}

#[cfg(unix)]
fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(bytes)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, bytes)
}

/// Is the credentials file readable by anyone but its owner?
#[cfg(unix)]
pub fn file_too_open() -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(credentials_path())
        .map(|m| m.permissions().mode() & 0o077 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
pub fn file_too_open() -> bool {
    false
}

#[cfg(unix)]
pub fn tighten() -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(credentials_path(), std::fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
pub fn tighten() -> std::io::Result<()> {
    Ok(())
}

pub fn delete() -> std::io::Result<bool> {
    let path = credentials_path();
    if path.exists() {
        std::fs::remove_file(&path)?;
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Decode the JWT payload without verifying the signature. Display-only.
pub fn decode_payload(jwt: &str) -> Option<JwtPayloadDisplay> {
    let parts: Vec<&str> = jwt.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let bytes = URL_SAFE_NO_PAD
        .decode(parts[1].trim_end_matches('='))
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// `2026-12-28 17:20 UTC` from a Unix time (civil-from-days, no deps; the old
/// `date -r` call was BSD-only and printed "epoch N" on Linux).
pub fn utc_string(epoch: i64) -> String {
    let days = epoch.div_euclid(86_400);
    let secs = epoch.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02} UTC",
        secs / 3_600,
        (secs % 3_600) / 60
    )
}

pub fn human_duration(secs: i64) -> String {
    let s = secs.unsigned_abs();
    let (d, h, m) = (s / 86_400, (s % 86_400) / 3_600, (s % 3_600) / 60);
    if d > 0 {
        format!("{d}d {h}h")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{m}m")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jwt(payload: &str) -> String {
        format!("e30.{}.sig", URL_SAFE_NO_PAD.encode(payload))
    }

    fn creds(jwt: String) -> Credentials {
        Credentials {
            jwt,
            identity: Identity {
                user_id: "abc".into(),
                identity: "x".into(),
                auth_method: "web3_wallet".into(),
                tier: "pro".into(),
            },
            saved_at: 0,
            base_url: String::new(),
        }
    }

    #[test]
    fn utc_string_matches_known_dates() {
        assert_eq!(utc_string(0), "1970-01-01 00:00 UTC");
        assert_eq!(utc_string(1_798_478_415), "2026-12-28 17:20 UTC");
        assert_eq!(utc_string(951_782_400), "2000-02-29 00:00 UTC");
    }

    #[test]
    fn owner_scope_prefers_the_wallet_then_the_user() {
        assert_eq!(
            creds(jwt(r#"{"sub":"abc","wallet":"W1"}"#)).owner_scope(),
            "W1"
        );
        assert_eq!(
            creds(jwt(r#"{"sub":"abc","wallet":""}"#)).owner_scope(),
            "user:abc"
        );
    }

    #[test]
    fn expiry_reads_from_the_token() {
        assert!(creds(jwt(&format!(r#"{{"exp":{}}}"#, now() - 5))).expired());
        assert!(!creds(jwt(&format!(r#"{{"exp":{}}}"#, now() + 500))).expired());
        assert!(!creds("not-a-jwt".into()).expired());
    }
}
