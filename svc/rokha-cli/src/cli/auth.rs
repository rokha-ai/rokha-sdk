//! Signing in and out.
//!
//! - `ro login`          browser sign-in (RFC 8628 device flow), 30 days
//! - `ro logout`         revokes the token on the server, then forgets it here
//! - `ro whoami`         who this machine is signed in as, checked live
//! - `ro auth refresh`   re-read your plan; renew the sign-in when it is close
//!   to expiring (`--renew` forces it)
//! - `ro auth token`     print the token for scripts (`ROKHA_TOKEN=…` elsewhere)

use crate::credentials::{self, human_duration, utc_string, Credentials, Identity};
use crate::gate;
use crate::render;
use crate::theme::{self, Theme};
use serde::{Deserialize, Serialize};
use std::process::{Command, Stdio};
use std::time::Duration;

const CLIENT_ID: &str = concat!("ro/", env!("CARGO_PKG_VERSION"));

/// Renew automatically when the sign-in has less than this left. A renewal
/// trades the token for a 24-hour one, so it never runs on a fresh 30-day
/// token unless asked (`ro auth refresh --renew`).
pub const RENEW_WITHIN: i64 = 2 * 86_400;

#[derive(Deserialize, Debug)]
struct StartResponse {
    device_code: String,
    user_code: String,
    verification_uri: String,
    verification_uri_complete: String,
    expires_in: i64,
    interval: i64,
}

#[derive(Deserialize, Debug)]
#[serde(tag = "status", rename_all = "snake_case")]
enum PollResponse {
    Pending,
    SlowDown {
        interval: i64,
    },
    Authorized {
        jwt: String,
        identity: IdentityResponse,
    },
    Expired,
    Denied,
}

#[derive(Deserialize, Debug)]
struct IdentityResponse {
    user_id: String,
    identity: String,
    auth_method: String,
    tier: String,
}

#[derive(Serialize)]
struct StartBody {
    scope: &'static str,
    client: &'static str,
}

/// The site that hosts the sign-in page for this API: `api.rokha.ai` → `rokha.ai`.
fn site_origin(base: &str) -> String {
    super::lab::site(base)
}

/// A server that never had its sign-in address set answers a localhost link
/// (seen on prod 2026-11-28). Point a non-local server's link at its own site.
pub fn fix_verification_link(link: &str, base: &str) -> String {
    let local = |s: &str| s.contains("://localhost") || s.contains("://127.0.0.1");
    if !local(link) || local(base) {
        return link.to_string();
    }
    let rest = link.splitn(4, '/').nth(3).unwrap_or("");
    format!("{}/{}", site_origin(base), rest)
}

/// `ro login`
pub async fn login(base_url: &str, no_browser: bool) -> i32 {
    let t = Theme::detect();
    let http = crate::api_client::http_client();

    let start: StartResponse = match http
        .post(format!("{base_url}/api/auth/cli/start"))
        .json(&StartBody {
            scope: "cli",
            client: CLIENT_ID,
        })
        .send()
        .await
        .and_then(|r| r.error_for_status())
    {
        Ok(resp) => match resp.json().await {
            Ok(s) => s,
            Err(e) => {
                eprintln!(
                    "{} ro login: unexpected answer from the server ({e})",
                    t.warn()
                );
                return 1;
            }
        },
        Err(e) => {
            eprintln!("{} ro login: could not reach {base_url} ({e})", t.warn());
            eprintln!(
                "  {}",
                t.dim("ro doctor checks the connection and the server address.")
            );
            return 1;
        }
    };
    let link = fix_verification_link(&start.verification_uri_complete, base_url);
    let page = fix_verification_link(&start.verification_uri, base_url);

    theme::banner("sign in");
    let code = if t.plain() {
        start.user_code.clone()
    } else {
        t.frost(
            start
                .user_code
                .chars()
                .flat_map(|c| [c, ' '])
                .collect::<String>()
                .trim_end(),
        )
    };
    let lines = vec![
        t.text("Confirm this code in your browser:"),
        String::new(),
        format!("    {code}"),
        String::new(),
        format!("{} {}", t.dim("page"), t.ice(&page)),
        format!("{} {}", t.dim("or  "), t.ice(&link)),
    ];
    println!("{}", t.card("ro login", &lines));
    println!();
    if !no_browser && open_browser(&link) {
        println!(
            "  {}",
            t.dim("Opened in your browser. Sign in there and approve.")
        );
    } else {
        println!("  {}", t.dim("Open the link above, sign in, and approve."));
    }
    println!();

    let started = std::time::Instant::now();
    let max_wait = Duration::from_secs(start.expires_in.max(30) as u64);
    let mut interval = Duration::from_secs(start.interval.max(1) as u64);
    let spin = theme::Spinner::start("waiting for you to approve");
    let outcome: Result<(String, IdentityResponse), String> = loop {
        if started.elapsed() > max_wait {
            break Err("the code expired before it was approved. Run `ro login` again.".into());
        }
        tokio::time::sleep(interval).await;
        let resp = match http
            .post(format!("{base_url}/api/auth/cli/poll"))
            .json(&serde_json::json!({ "device_code": start.device_code }))
            .send()
            .await
        {
            Ok(r) => r,
            Err(_) => continue,
        };
        if !resp.status().is_success() {
            break Err(format!("the server answered {}", resp.status()));
        }
        match resp.json::<PollResponse>().await {
            Ok(PollResponse::Pending) => {}
            Ok(PollResponse::SlowDown { interval: i }) => {
                interval = Duration::from_secs(i.max(1) as u64)
            }
            Ok(PollResponse::Expired) => {
                break Err("the code expired. Run `ro login` again.".into())
            }
            Ok(PollResponse::Denied) => break Err("the sign-in was denied.".into()),
            Ok(PollResponse::Authorized { jwt, identity }) => break Ok((jwt, identity)),
            Err(_) => {}
        }
    };
    spin.stop();

    let (jwt, identity) = match outcome {
        Ok(x) => x,
        Err(e) => {
            eprintln!("{} ro login: {e}", t.warn());
            return 1;
        }
    };
    let creds = Credentials {
        jwt,
        identity: Identity {
            user_id: identity.user_id,
            identity: identity.identity,
            auth_method: identity.auth_method,
            tier: identity.tier,
        },
        saved_at: credentials::now(),
        base_url: base_url.to_string(),
    };
    if let Err(e) = credentials::save(&creds) {
        eprintln!("{} ro login: could not save the sign-in: {e}", t.warn());
        return 1;
    }
    println!(
        "{} signed in as {}",
        t.check(),
        t.frost(&theme::short(&creds.identity.identity))
    );
    // Show what the account holds right away, so "do I have the Lab" is
    // answered before the first real command.
    match gate::session(base_url).await {
        Ok(s) => {
            println!();
            println!("{}", super::home::account_card(&t, &s));
            if s.has_lab() {
                println!();
                println!(
                    "  {}  {}",
                    t.dim("next"),
                    t.ice_bold("ro agent  ·  ro desk  ·  ro tools")
                );
            } else {
                println!("{}", gate::upsell_card(&t, "The CLI", &s));
            }
        }
        Err(_) => println!(
            "  {}",
            t.dim("Saved. `ro plan` shows what the account holds.")
        ),
    }
    println!();
    0
}

/// `ro whoami`
pub async fn whoami(base: &str) -> i32 {
    let t = Theme::detect();
    let Some(creds) = credentials::load() else {
        eprintln!("Not signed in. Run `ro login`.");
        return 1;
    };
    let claims = creds.claims();
    let live = gate::session(base).await;
    if render::json_mode() {
        render::print_raw(&serde_json::json!({
            "identity": creds.identity,
            "base_url": base,
            "expires_at": claims.as_ref().map(|c| c.exp),
            "scopes": claims.as_ref().map(|c| c.scopes.clone()),
            "source": if credentials::Credentials::from_env() { "ROKHA_TOKEN" } else { "file" },
            "access": live.as_ref().ok().map(|s| s.access.clone()),
        }));
        return 0;
    }
    println!();
    println!("  {}", t.frost(&creds.identity.identity));
    println!("  {}", t.kv("user", &creds.identity.user_id));
    println!("  {}", t.kv("signed in by", &creds.identity.auth_method));
    match &live {
        Ok(s) => println!(
            "  {}",
            t.kv(
                "plan",
                &(if s.has_lab() {
                    t.ok(&s.access_label())
                } else {
                    t.amber(&s.access_label())
                })
            )
        ),
        Err(_) => println!(
            "  {}",
            t.kv("plan", &t.amber("could not check (ro doctor)"))
        ),
    }
    println!("  {}", t.kv("server", base));
    if let Some(c) = &claims {
        if c.exp > 0 {
            let left = c.exp - credentials::now();
            let when = if left < 0 {
                format!("expired {} ago", human_duration(left))
            } else {
                format!("in {}", human_duration(left))
            };
            println!(
                "  {}",
                t.kv("expires", &format!("{} ({when})", utc_string(c.exp)))
            );
        }
        if !c.scopes.is_empty() {
            println!("  {}", t.kv("scopes", &c.scopes.join(", ")));
        }
    }
    let src = if credentials::Credentials::from_env() {
        "ROKHA_TOKEN (environment)".to_string()
    } else {
        credentials::credentials_path().display().to_string()
    };
    println!("  {}", t.kv("from", &t.faint(&src)));
    println!();
    0
}

/// `ro logout` — revoke on the server, then forget here.
pub async fn logout(base: &str) -> i32 {
    let t = Theme::detect();
    if credentials::Credentials::from_env() {
        println!(
            "{} signed in by ROKHA_TOKEN: unset it to sign out (`unset ROKHA_TOKEN`).",
            t.warn()
        );
    }
    let revoked = match credentials::load() {
        Some(c) if !credentials::Credentials::from_env() => {
            let r = crate::api_client::http_client()
                .post(format!("{base}/api/auth/logout"))
                .bearer_auth(&c.jwt)
                .send()
                .await;
            matches!(r, Ok(ref resp) if resp.status().is_success())
        }
        _ => false,
    };
    match credentials::delete() {
        Ok(true) => {
            println!(
                "{} signed out{}",
                t.check(),
                if revoked {
                    t.dim(" · the token is revoked on the server")
                } else {
                    t.dim(" · forgotten here (the server could not be told)")
                }
            );
            0
        }
        Ok(false) => {
            println!("{}", t.dim("Already signed out."));
            0
        }
        Err(e) => {
            eprintln!("{} could not remove the sign-in: {e}", t.warn());
            1
        }
    }
}

/// Trade the current token for a fresh one (`POST /api/auth/refresh`). The
/// server re-reads the tier; the answer is a 24-hour CLI-scoped token.
pub async fn renew(base: &str, creds: &Credentials) -> Result<Credentials, String> {
    let r = crate::api_client::http_client()
        .post(format!("{base}/api/auth/refresh"))
        .bearer_auth(&creds.jwt)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = r.status().as_u16();
    let v: serde_json::Value = r.json().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(render::s(&v, &["message", "error"])
            .chars()
            .take(120)
            .collect::<String>()
            + &format!(" (HTTP {status})"));
    }
    let token = render::s(&v, &["token", "session_token", "access_token"]);
    if token.is_empty() {
        return Err("no token in the answer".into());
    }
    let mut next = creds.clone();
    next.jwt = token;
    let tier = render::s(&v, &["tier"]);
    if !tier.is_empty() {
        next.identity.tier = tier;
    }
    next.saved_at = credentials::now();
    credentials::save(&next).map_err(|e| e.to_string())?;
    Ok(next)
}

/// `ro auth refresh [--renew]`
pub async fn refresh(base: &str, force: bool) -> i32 {
    let t = Theme::detect();
    let Some(creds) = credentials::load() else {
        eprintln!("Not signed in. Run `ro login`.");
        return 1;
    };
    let left = creds.expires_in().unwrap_or(i64::MAX);
    let from_env = credentials::Credentials::from_env();
    if (force || left < RENEW_WITHIN) && !from_env {
        match renew(base, &creds).await {
            Ok(n) => println!(
                "{} sign-in renewed · good for {}",
                t.check(),
                human_duration(n.expires_in().unwrap_or(0))
            ),
            Err(e) => {
                eprintln!("{} could not renew: {e}", t.warn());
                eprintln!(
                    "  {}",
                    t.dim("Past the renewal window the only way back is `ro login`.")
                );
                return 1;
            }
        }
    } else if !from_env {
        println!(
            "{} sign-in good for {} · no renewal needed",
            t.check(),
            human_duration(left)
        );
    }
    match gate::session(base).await {
        Ok(s) => {
            // Keep the cached tier honest for anything that reads the file.
            if !from_env {
                if let Some(mut c) = credentials::load() {
                    let tier = s
                        .access
                        .get("tier")
                        .and_then(|x| x.as_str())
                        .unwrap_or(if s.has_lab() { "pro" } else { "free" });
                    c.identity.tier = tier.to_string();
                    let _ = credentials::save(&c);
                }
            }
            println!();
            println!("{}", super::home::account_card(&t, &s));
            println!();
            0
        }
        Err(r) => {
            eprintln!(
                "{}",
                gate::refusal_card(&Theme::detect_err(), "ro auth refresh", &r)
            );
            2
        }
    }
}

/// `ro auth token` — the raw token on stdout, for `ROKHA_TOKEN=$(ro auth token)`.
pub fn token() -> i32 {
    match credentials::load() {
        Some(c) => {
            println!("{}", c.jwt);
            0
        }
        None => {
            eprintln!("Not signed in. Run `ro login`.");
            1
        }
    }
}

pub fn open_browser(url: &str) -> bool {
    if std::env::var_os("RO_NO_BROWSER").is_some() {
        return false;
    }
    let (cmd, args): (&str, Vec<&str>) = if cfg!(target_os = "macos") {
        ("open", vec![url])
    } else if cfg!(target_os = "windows") {
        ("cmd", vec!["/C", "start", "", url])
    } else if std::env::var_os("WSL_DISTRO_NAME").is_some()
        && Command::new("wslview")
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok()
    {
        ("wslview", vec![url])
    } else {
        ("xdg-open", vec![url])
    };
    Command::new(cmd)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|mut c| {
            std::thread::spawn(move || {
                let _ = c.wait();
            });
            true
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_localhost_sign_in_link_from_a_real_server_is_pointed_home() {
        assert_eq!(
            fix_verification_link("http://localhost:5173/cli?code=AB-CD", "https://rokha.ai"),
            "https://rokha.ai/cli?code=AB-CD"
        );
        assert_eq!(
            fix_verification_link("http://localhost:5173/cli", "https://api.rokha.ai"),
            "https://rokha.ai/cli"
        );
        // A real link, or a local server, is left alone.
        assert_eq!(
            fix_verification_link("https://rokha.ai/cli", "https://api.rokha.ai"),
            "https://rokha.ai/cli"
        );
        assert_eq!(
            fix_verification_link("http://localhost:5173/cli", "http://localhost:3000"),
            "http://localhost:5173/cli"
        );
    }
}
