//! Your paired phones (the companion at rokha.ai/m).
//!
//! - `ro devices`                        every phone paired with your account
//! - `ro devices unpair <id>`            unpair one: its sessions end at once
//! - `ro devices approvals <id> on|off`  let a phone approve Signet actions
//!
//! A phone is paired from the Lab (a one-time QR); the terminal only reads
//! and removes them. These need a sign-in, not the Lab: anyone must always be
//! able to see and unpair what holds their account. The server checks every
//! door against the verified token (a device belongs to its owner only).

use crate::gate::{self, Session};
use crate::render::{self, arr, s, when};
use crate::theme::{self, Theme};
use serde_json::{json, Value};

async fn signed_in(base: &str, feature: &str) -> Result<Session, i32> {
    let spin = theme::Spinner::start("checking your sign-in");
    let got = gate::session(base).await;
    spin.stop();
    got.map_err(|r| {
        eprintln!("{}", gate::refusal_card(&Theme::detect_err(), feature, &r));
        2
    })
}

/// A device id as one path segment: letters, digits, `-` and `_` only.
pub fn safe_id(id: &str) -> Option<String> {
    let id = id.trim();
    (!id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
    .then(|| id.to_string())
}

fn url(base: &str, id: Option<&str>) -> String {
    let b = format!("{}/api/devices", base.trim_end_matches('/'));
    match id {
        Some(id) => format!("{b}/{id}"),
        None => b,
    }
}

async fn send(req: reqwest::RequestBuilder) -> Result<Value, String> {
    let resp = req.send().await.map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();
    let v: Value = resp.json().await.unwrap_or(Value::Null);
    if !(200..300).contains(&status) {
        let msg = s(&v, &["message", "error", "code"]);
        return Err(match status {
            404 => "No paired phone by that id. `ro devices` lists them.".into(),
            _ if msg.is_empty() => format!("HTTP {status}"),
            _ => format!("HTTP {status}: {msg}"),
        });
    }
    Ok(v)
}

fn fail(feature: &str, e: &str) -> i32 {
    let t = Theme::detect_err();
    eprintln!("{} {feature}: {e}", t.warn());
    1
}

/// `ro devices`
pub async fn list(base: &str) -> i32 {
    let sess = match signed_in(base, "ro devices").await {
        Ok(s) => s,
        Err(c) => return c,
    };
    let http = crate::api_client::http_client();
    let spin = theme::Spinner::start("reading your phones");
    let got = send(http.get(url(base, None)).bearer_auth(sess.jwt())).await;
    spin.stop();
    let v = match got {
        Ok(v) => v,
        Err(e) => return fail("ro devices", &e),
    };
    if render::json_mode() {
        render::print_raw(&v);
        return 0;
    }
    let t = Theme::detect();
    let list = arr(&v, &["devices", "data.devices", "data"]);
    println!();
    if list.is_empty() {
        println!("  {}", t.dim("No phone is paired with your account."));
        println!(
            "  {}",
            t.faint("Pair one from your Desk (rokha.ai/desk): open the menu, Connect your phone, then scan.")
        );
        println!();
        return 0;
    }
    let rows: Vec<Vec<String>> = list
        .iter()
        .map(|d| {
            let approvals = d
                .get("signet_approvals")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            let this = d
                .get("is_this_device")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            let label = crate::live::clean(&s(d, &["label"]), 40, false);
            vec![
                t.text(&format!(
                    "{}{}",
                    if label.is_empty() {
                        "(unnamed)"
                    } else {
                        label.as_str()
                    },
                    if this { " (this one)" } else { "" }
                )),
                t.dim(&crate::live::clean(&s(d, &["platform"]), 20, false)),
                t.dim(&when(&s(d, &["last_seen_at"]))),
                if approvals {
                    t.amber("on")
                } else {
                    t.faint("off")
                },
                t.faint(&s(d, &["id"])),
            ]
        })
        .collect();
    print!(
        "{}",
        render::table(
            &t,
            &["phone", "platform", "last seen", "approvals", "id"],
            &rows
        )
    );
    println!();
    println!(
        "  {}",
        t.faint("ro devices unpair <id> · ro devices approvals <id> on|off")
    );
    println!();
    0
}

/// `ro devices unpair <id>`
pub async fn unpair(base: &str, id: &str) -> i32 {
    let Some(id) = safe_id(id) else {
        return fail("ro devices unpair", "that is not a device id");
    };
    let sess = match signed_in(base, "ro devices unpair").await {
        Ok(s) => s,
        Err(c) => return c,
    };
    let http = crate::api_client::http_client();
    match send(http.delete(url(base, Some(&id))).bearer_auth(sess.jwt())).await {
        Ok(v) => {
            if render::json_mode() {
                render::print_raw(&v);
            } else {
                let t = Theme::detect();
                println!(
                    "{} unpaired {} · its sessions have ended",
                    t.check(),
                    t.faint(&id)
                );
            }
            0
        }
        Err(e) => fail("ro devices unpair", &e),
    }
}

/// `ro devices approvals <id> on|off`
pub async fn approvals(base: &str, id: &str, on: bool) -> i32 {
    let Some(id) = safe_id(id) else {
        return fail("ro devices approvals", "that is not a device id");
    };
    let sess = match signed_in(base, "ro devices approvals").await {
        Ok(s) => s,
        Err(c) => return c,
    };
    let http = crate::api_client::http_client();
    let req = http
        .patch(url(base, Some(&id)))
        .bearer_auth(sess.jwt())
        .json(&json!({ "signet_approvals": on }));
    match send(req).await {
        Ok(v) => {
            if render::json_mode() {
                render::print_raw(&v);
            } else {
                let t = Theme::detect();
                if on {
                    println!(
                        "{} {} may approve Signet actions (each one press-and-hold on the phone)",
                        t.check(),
                        t.faint(&id)
                    );
                } else {
                    println!(
                        "{} {} can no longer approve Signet actions",
                        t.check(),
                        t.faint(&id)
                    );
                }
            }
            0
        }
        Err(e) => fail("ro devices approvals", &e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_id_reaches_the_path() {
        assert_eq!(
            safe_id(" 0b8f2c1e-1111-4a2b-9c3d-aaaaaaaaaaaa "),
            Some("0b8f2c1e-1111-4a2b-9c3d-aaaaaaaaaaaa".into())
        );
        assert_eq!(safe_id("../admin"), None);
        assert_eq!(safe_id("a/b"), None);
        assert_eq!(safe_id("a?x=1"), None);
        assert_eq!(safe_id(""), None);
        assert_eq!(safe_id(&"a".repeat(65)), None);
    }

    #[test]
    fn device_doors() {
        assert_eq!(
            url("https://rokha.ai/", None),
            "https://rokha.ai/api/devices"
        );
        assert_eq!(
            url("https://rokha.ai", Some("d1")),
            "https://rokha.ai/api/devices/d1"
        );
    }
}
