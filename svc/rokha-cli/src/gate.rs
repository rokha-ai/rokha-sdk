//! Sign-in + the Lab, checked live (founder, 2026-11-28: "cli is blocked
//! behind a lab subscription and auth").
//!
//! Every value command needs a signed-in account WITH the Lab. The answer
//! comes from the server on every command (`GET /api/studio/access`, the same
//! entitlement resolver every door uses), never from the tier frozen into a
//! 30-day CLI token, so a lapsed month stops the CLI at once and a fresh one
//! opens it without a re-login. It fails CLOSED: no answer means no Lab.
//!
//! This is the honest front gate, not the security boundary: the server
//! enforces tier on every door regardless. Refusals are loud and name the way
//! up. Login, logout, whoami, status, version, config, doctor, `ro plan` and
//! `ro open` stay open so anyone can get in.

use crate::credentials::{self, Credentials};
use crate::theme::{self, Theme};
use serde_json::Value;
use std::time::Duration;

pub const PRICING_URL: &str = "https://rokha.ai/pricing";
const FALLBACK_MONTH_USD: f64 = 29.99;

/// A signed-in caller and what the server says they hold right now.
pub struct Session {
    pub creds: Credentials,
    pub access: Value,
}

impl Session {
    pub fn jwt(&self) -> &str {
        &self.creds.jwt
    }

    pub fn has_lab(&self) -> bool {
        self.access
            .get("studio")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }

    pub fn lab(&self) -> &Value {
        self.access.get("lab").unwrap_or(&Value::Null)
    }

    /// How the account holds the Lab, in plain words.
    pub fn access_label(&self) -> String {
        match self.access.get("access").and_then(|v| v.as_str()) {
            Some("licensed") | Some("rent") => "the Lab".into(),
            Some("holder") => "the Lab (held)".into(),
            Some("house") => "the Lab (House)".into(),
            Some("trialing") => "the Lab (trial)".into(),
            Some("free_window") => "the Lab (open window)".into(),
            _ => "free account".into(),
        }
    }

    pub fn month_usd(&self) -> f64 {
        self.access
            .pointer("/doors/month_usd")
            .and_then(|v| v.as_f64())
            .unwrap_or(FALLBACK_MONTH_USD)
    }
}

/// Why a session could not be had.
pub enum Refusal {
    NotSignedIn,
    Expired,
    Revoked,
    Unreachable(String),
}

/// Load the local sign-in and ask the server what it holds. No upsell here:
/// callers that only SHOW the state (`ro plan`, the home screen) use this.
pub async fn session(base: &str) -> Result<Session, Refusal> {
    let creds = credentials::load().ok_or(Refusal::NotSignedIn)?;
    if creds.expired() {
        return Err(Refusal::Expired);
    }
    let http = reqwest::Client::builder()
        .user_agent(crate::api_client::USER_AGENT)
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| Refusal::Unreachable(e.to_string()))?;
    let resp = http
        .get(format!("{}/api/studio/access", base.trim_end_matches('/')))
        .bearer_auth(&creds.jwt)
        .send()
        .await
        .map_err(|e| Refusal::Unreachable(e.to_string()))?;
    let status = resp.status().as_u16();
    if status == 401 || status == 403 {
        return Err(Refusal::Revoked);
    }
    if !(200..300).contains(&status) {
        return Err(Refusal::Unreachable(format!("HTTP {status}")));
    }
    let access: Value = resp
        .json()
        .await
        .map_err(|e| Refusal::Unreachable(e.to_string()))?;
    Ok(Session { creds, access })
}

/// Require a signed-in account with the Lab. On refusal prints the loud card
/// and returns the exit code (2).
pub async fn require_lab(base: &str, feature: &str) -> Result<Session, i32> {
    let t = Theme::detect_err();
    let spin = theme::Spinner::start("checking your Lab access");
    let got = session(base).await;
    spin.stop();
    match got {
        Ok(s) if s.has_lab() => Ok(s),
        Ok(s) => {
            eprintln!("{}", upsell_card(&t, feature, &s));
            Err(2)
        }
        Err(r) => {
            eprintln!("{}", refusal_card(&t, feature, &r));
            Err(2)
        }
    }
}

pub fn refusal_card(t: &Theme, feature: &str, r: &Refusal) -> String {
    let lock = if t.unicode { "🔒 " } else { "" };
    let cmd = |c: &str, what: &str| format!("{}  {}", t.ice_bold(&format!("{c:<9}")), t.dim(what));
    let lines: Vec<String> = match r {
        Refusal::NotSignedIn => vec![
            t.text(&format!(
                "{feature} needs a signed-in account with the Lab."
            )),
            String::new(),
            cmd("ro login", "sign in through your browser"),
            cmd("ro plan", "see what your account holds"),
        ],
        Refusal::Expired => vec![
            t.text("Your CLI sign-in has expired."),
            String::new(),
            cmd("ro login", "sign in again (a sign-in lasts 30 days)"),
        ],
        Refusal::Revoked => vec![
            t.text("The server no longer accepts this sign-in."),
            t.dim("It was revoked, or it belongs to another server."),
            String::new(),
            cmd("ro login", "sign in again"),
            cmd("ro doctor", "check the server address"),
        ],
        Refusal::Unreachable(e) => vec![
            t.text("Could not confirm your Lab access, so nothing ran."),
            t.dim(&theme::trunc(e, 60)),
            String::new(),
            cmd("ro doctor", "check the connection"),
        ],
    };
    format!("\n{}\n", t.card(&format!("{lock}{feature}"), &lines))
}

pub fn upsell_card(t: &Theme, feature: &str, s: &Session) -> String {
    let lock = if t.unicode { "🔒 " } else { "" };
    let lines = vec![
        t.text(&format!("{feature} comes with the Lab.")),
        t.dim(&format!(
            "Signed in as {} · {}",
            theme::short(&s.creds.identity.identity),
            s.access_label()
        )),
        String::new(),
        format!(
            "{}  {}",
            t.frost(&format!("The Lab · ${:.2} a month", s.month_usd())),
            t.dim("full access to everything")
        ),
        format!("{} {}", t.ice(t.arrow()), t.ice(PRICING_URL)),
        String::new(),
        t.dim("Then run `ro plan`. No new sign-in needed."),
    ];
    format!("\n{}\n", t.card(&format!("{lock}{feature}"), &lines))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credentials::Identity;
    use serde_json::json;

    fn session_with(access: Value) -> Session {
        Session {
            creds: Credentials {
                jwt: "x".into(),
                identity: Identity {
                    user_id: "u".into(),
                    identity: "someone".into(),
                    auth_method: "google".into(),
                    tier: "pro".into(),
                },
                saved_at: 0,
                base_url: "https://rokha.ai".into(),
            },
            access,
        }
    }

    #[test]
    fn only_the_servers_studio_flag_opens_the_lab() {
        // The token's frozen tier says "pro"; the server says no. No Lab.
        assert!(!session_with(json!({"studio": false, "access": "none"})).has_lab());
        assert!(!session_with(json!({})).has_lab());
        assert!(!session_with(json!({"studio": "true"})).has_lab());
        assert!(session_with(json!({"studio": true, "access": "licensed"})).has_lab());
    }

    #[test]
    fn the_price_comes_from_the_server_with_a_fallback() {
        assert_eq!(
            session_with(json!({"doors": {"month_usd": 19.5}})).month_usd(),
            19.5
        );
        assert_eq!(session_with(json!({})).month_usd(), FALLBACK_MONTH_USD);
    }

    #[test]
    fn the_upsell_never_names_the_coin() {
        let t = Theme {
            mode: crate::theme::ColorMode::Plain,
            unicode: true,
        };
        let card = upsell_card(&t, "ro agent", &session_with(json!({"studio": false})));
        let lower = card.to_lowercase();
        assert!(!lower.contains("$rokha") && !lower.contains("hold 1"));
        assert!(card.contains(PRICING_URL));
    }
}
