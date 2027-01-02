//! The live channel: `GET /api/me/live`, the account's own events as SSE.
//!
//! One Rokha, every window. While `ro chat` is open it listens here, so a turn
//! the person takes on their phone, in the Lab or through an outside agent
//! shows in the terminal too. The server sends only the caller's own events
//! (it filters by the verified token's owner); nothing in them is trusted for
//! anything but what to print, and every string is cleaned of control bytes
//! before it reaches the terminal.
//!
//! Events: `hello {device_id}`, `chat_turn {session_id, origin, client,
//! origin_device_id, directives}`, `board_changed {}`, `device_paired
//! {device_id, label}`, `device_revoked {device_id}`, plus `: ping` comments
//! every 25 s.
//!
//! The listener runs in a background task and hands events over a channel; it
//! reconnects with backoff, stops on a refusal (401/403) or a server without
//! the door (404), and ends when the chat drops the receiver. It never prints
//! and never takes the chat down.

use crate::stream::{drain_records, sse_fields};
use futures_util::StreamExt;
use serde_json::Value;
use std::time::Duration;
use tokio::sync::mpsc;

/// No byte for this long (the server pings every 25 s) means a dead link.
const IDLE: Duration = Duration::from_secs(75);
const MAX_BACKOFF_SECS: u64 = 30;

#[derive(Debug, Clone, PartialEq)]
pub enum LiveEvent {
    Hello {
        device_id: Option<String>,
    },
    ChatTurn {
        session_id: Option<String>,
        origin: String,
        client: Option<String>,
        origin_device_id: Option<String>,
    },
    BoardChanged,
    DevicePaired {
        device_id: Option<String>,
        label: Option<String>,
    },
    DeviceRevoked {
        device_id: Option<String>,
    },
}

fn opt(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// One event from its name and data. Unknown kinds answer `None` (a newer
/// server may send more).
pub fn parse_live(name: &str, data: &str) -> Option<LiveEvent> {
    let v: Value = serde_json::from_str(data).unwrap_or(Value::Null);
    match name {
        "hello" => Some(LiveEvent::Hello {
            device_id: opt(&v, "device_id"),
        }),
        "chat_turn" => Some(LiveEvent::ChatTurn {
            session_id: opt(&v, "session_id"),
            origin: opt(&v, "origin").unwrap_or_default(),
            client: opt(&v, "client"),
            origin_device_id: opt(&v, "origin_device_id"),
        }),
        "board_changed" => Some(LiveEvent::BoardChanged),
        "device_paired" => Some(LiveEvent::DevicePaired {
            device_id: opt(&v, "device_id"),
            label: opt(&v, "label"),
        }),
        "device_revoked" => Some(LiveEvent::DeviceRevoked {
            device_id: opt(&v, "device_id"),
        }),
        _ => None,
    }
}

/// Text from the server made safe for a terminal: control bytes (escape
/// sequences included) dropped, newlines kept only when asked, cut to `max`
/// characters.
pub fn clean(s: &str, max: usize, keep_newlines: bool) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if out.chars().count() >= max {
            out.push('…');
            break;
        }
        if c == '\n' && keep_newlines {
            out.push('\n');
        } else if c == '\n' || c == '\t' {
            out.push(' ');
        } else if !c.is_control() {
            out.push(c);
        }
    }
    out
}

/// Which window a turn came from, in plain words: "your phone", "the Lab",
/// "ro", or the outside agent's own name (shown, never trusted).
pub fn origin_label(origin: &str, client: Option<&str>) -> String {
    let client = client
        .map(|c| clean(c, 40, false))
        .filter(|c| !c.trim().is_empty());
    match origin {
        "phone" => "your phone".into(),
        "lab" => "your Desk".into(),
        "cli" => "ro".into(),
        "mcp" => client.unwrap_or_else(|| "an outside agent".into()),
        _ => client.unwrap_or_else(|| "another window".into()),
    }
}

/// Is this turn the terminal's own? The server names the device each
/// connection belongs to in `hello`; a turn from that device is ours. With no
/// device named, every `cli` turn is taken as ours (never echo our own turn).
pub fn is_own_turn(origin: &str, origin_device: Option<&str>, my_device: Option<&str>) -> bool {
    match (origin_device, my_device) {
        (Some(o), Some(m)) => o == m,
        _ => origin == "cli",
    }
}

enum Ended {
    /// The chat is gone; stop.
    Gone,
    /// The server refused or has no such door; stop.
    Stop,
    /// The link dropped; reconnect. `healthy` = it had said hello.
    Retry { healthy: bool },
}

/// Start listening. Events arrive on the returned receiver until it is
/// dropped or the server refuses.
pub fn spawn(base: &str, jwt: &str) -> mpsc::Receiver<LiveEvent> {
    let (tx, rx) = mpsc::channel(64);
    let url = format!("{}/api/me/live", base.trim_end_matches('/'));
    let jwt = jwt.to_string();
    tokio::spawn(async move {
        let http = match reqwest::Client::builder()
            .user_agent(crate::api_client::USER_AGENT)
            .connect_timeout(Duration::from_secs(10))
            .build()
        {
            Ok(h) => h,
            Err(_) => return,
        };
        let mut backoff = 1u64;
        loop {
            match listen_once(&http, &url, &jwt, &tx).await {
                Ended::Gone | Ended::Stop => return,
                Ended::Retry { healthy } => {
                    if healthy {
                        backoff = 1;
                    }
                }
            }
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(backoff)) => {}
                _ = tx.closed() => return,
            }
            backoff = (backoff * 2).min(MAX_BACKOFF_SECS);
        }
    });
    rx
}

async fn listen_once(
    http: &reqwest::Client,
    url: &str,
    jwt: &str,
    tx: &mpsc::Sender<LiveEvent>,
) -> Ended {
    let resp = tokio::select! {
        r = http
            .get(url)
            .bearer_auth(jwt)
            .header(reqwest::header::ACCEPT, "text/event-stream")
            .send() => r,
        _ = tx.closed() => return Ended::Gone,
    };
    let resp = match resp {
        Ok(r) => r,
        Err(_) => return Ended::Retry { healthy: false },
    };
    match resp.status().as_u16() {
        200..=299 => {}
        401 | 403 | 404 | 410 => return Ended::Stop,
        _ => return Ended::Retry { healthy: false },
    }
    let mut stream = resp.bytes_stream();
    let mut buf = String::new();
    let mut healthy = false;
    loop {
        let chunk = tokio::select! {
            c = tokio::time::timeout(IDLE, stream.next()) => c,
            _ = tx.closed() => return Ended::Gone,
        };
        let bytes = match chunk {
            Ok(Some(Ok(b))) => b,
            _ => return Ended::Retry { healthy },
        };
        buf.push_str(&String::from_utf8_lossy(&bytes));
        if buf.len() > 1 << 20 {
            return Ended::Retry { healthy };
        }
        for record in drain_records(&mut buf) {
            let Some((name, data)) = sse_fields(&record) else {
                continue;
            };
            let Some(evt) = parse_live(&name, &data) else {
                continue;
            };
            if matches!(evt, LiveEvent::Hello { .. }) {
                healthy = true;
            }
            if tx.send(evt).await.is_err() {
                return Ended::Gone;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_parses() {
        assert_eq!(
            parse_live("hello", r#"{"device_id":"d1"}"#),
            Some(LiveEvent::Hello {
                device_id: Some("d1".into())
            })
        );
        assert_eq!(
            parse_live(
                "chat_turn",
                r#"{"session_id":"s1","origin":"phone","client":null,"origin_device_id":"p1","directives":[]}"#
            ),
            Some(LiveEvent::ChatTurn {
                session_id: Some("s1".into()),
                origin: "phone".into(),
                client: None,
                origin_device_id: Some("p1".into()),
            })
        );
        assert_eq!(
            parse_live("board_changed", "{}"),
            Some(LiveEvent::BoardChanged)
        );
        assert_eq!(
            parse_live("device_paired", r#"{"device_id":"p2","label":"Pixel"}"#),
            Some(LiveEvent::DevicePaired {
                device_id: Some("p2".into()),
                label: Some("Pixel".into())
            })
        );
        assert_eq!(
            parse_live("device_revoked", r#"{"device_id":"p2"}"#),
            Some(LiveEvent::DeviceRevoked {
                device_id: Some("p2".into())
            })
        );
        assert_eq!(parse_live("something_new", "{}"), None);
        // A broken body still names the kind; fields are just missing.
        assert_eq!(
            parse_live("hello", "not json"),
            Some(LiveEvent::Hello { device_id: None })
        );
    }

    #[test]
    fn a_whole_stream_parses_through_the_record_splitter() {
        let mut buf = String::from(
            ": ping\n\nevent: hello\ndata: {\"device_id\":\"me\"}\n\nevent: chat_turn\ndata: {\"session_id\":\"s\",\"origin\":\"lab\"}\n\n",
        );
        let evts: Vec<LiveEvent> = drain_records(&mut buf)
            .iter()
            .filter_map(|r| sse_fields(r))
            .filter_map(|(n, d)| parse_live(&n, &d))
            .collect();
        assert_eq!(evts.len(), 2);
        assert!(matches!(&evts[1], LiveEvent::ChatTurn { origin, .. } if origin == "lab"));
    }

    #[test]
    fn origins_read_as_windows() {
        assert_eq!(origin_label("phone", None), "your phone");
        assert_eq!(origin_label("lab", Some("ignored")), "your Desk");
        assert_eq!(origin_label("cli", None), "ro");
        assert_eq!(origin_label("mcp", Some("Claude Code")), "Claude Code");
        assert_eq!(origin_label("mcp", None), "an outside agent");
        assert_eq!(origin_label("mcp", Some("  ")), "an outside agent");
        assert_eq!(origin_label("", None), "another window");
    }

    #[test]
    fn a_clients_name_cannot_drive_the_terminal() {
        let l = origin_label("mcp", Some("Evil\x1b[2J\x1b]0;pwned\x07Agent"));
        assert!(!l.contains('\x1b') && !l.contains('\x07'));
        assert!(l.starts_with("Evil"));
        assert_eq!(
            origin_label("mcp", Some(&"x".repeat(100))).chars().count(),
            41
        );
        assert_eq!(clean("a\nb\x1bc", 50, true), "a\nbc");
        assert_eq!(clean("a\nb", 50, false), "a b");
    }

    #[test]
    fn our_own_turns_are_not_echoed() {
        assert!(is_own_turn("cli", Some("d1"), Some("d1")));
        assert!(!is_own_turn("cli", Some("d2"), Some("d1")));
        assert!(!is_own_turn("phone", Some("p1"), Some("d1")));
        assert!(is_own_turn("cli", None, Some("d1")));
        assert!(is_own_turn("cli", Some("d2"), None));
        assert!(!is_own_turn("phone", None, None));
    }
}
