//! Conversations with Rokha: the saved sessions (the same list the site's
//! chat history shows) and her live memory of you.
//!
//! - `ro session list`            saved conversations, newest first
//! - `ro session show <id>`       read one back
//! - `ro session new`             start fresh (clears her live memory too)
//! - `ro session resume <id>`     carry an old conversation on
//! - `ro session delete <id>`     remove one
//! - `ro session clear`           wipe her live memory of you; saved ones stay
//! - `ro session current`         the conversation every window opens
//!
//! Every door is owner-checked on the server against the verified token: the
//! owner scope we send must equal the token's own, or the server refuses.

use crate::gate::Session;
use crate::render::{self, arr, s, when};
use crate::theme::{self, Theme};
use serde_json::{json, Value};

fn base_sessions(base: &str) -> String {
    format!(
        "{}/api/agents/rokha-agent/sessions",
        base.trim_end_matches('/')
    )
}

async fn send(req: reqwest::RequestBuilder) -> Result<Value, String> {
    let resp = req.send().await.map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();
    let v: Value = resp.json().await.unwrap_or(Value::Null);
    if !(200..300).contains(&status) {
        let msg = s(&v, &["message", "error"]);
        return Err(format!(
            "HTTP {status}{}",
            if msg.is_empty() {
                String::new()
            } else {
                format!(": {msg}")
            }
        ));
    }
    Ok(v)
}

/// Start a saved session. Returns its id.
pub async fn create(http: &reqwest::Client, base: &str, sess: &Session) -> Result<String, String> {
    let v = send(
        http.post(format!("{}/new", base_sessions(base)))
            .bearer_auth(sess.jwt())
            .json(&json!({ "wallet_address": sess.creds.owner_scope() })),
    )
    .await?;
    let id = s(&v, &["data.session_id", "data.id", "session_id", "id"]);
    if id.is_empty() {
        Err("no session id in the answer".into())
    } else {
        Ok(id)
    }
}

/// Save one exchange into a session (what the site does after every turn).
pub async fn append(
    http: &reqwest::Client,
    base: &str,
    sess: &Session,
    id: &str,
    user: &str,
    agent: &str,
    model: Option<&str>,
) -> Result<(), String> {
    send(
        http.post(format!("{}/{id}/append", base_sessions(base)))
            .bearer_auth(sess.jwt())
            .json(&json!({
                "wallet_address": sess.creds.owner_scope(),
                "user_message": user,
                "agent_message": agent,
                "model_used": model,
            })),
    )
    .await
    .map(|_| ())
}

/// The account's current conversation: the one most recently touched in any
/// window (the Lab, the phone, `ro`, an outside agent). `None` when there is
/// none yet.
pub async fn current(
    http: &reqwest::Client,
    base: &str,
    sess: &Session,
) -> Result<Option<String>, String> {
    let v = send(
        http.get(format!("{}/current", base_sessions(base)))
            .bearer_auth(sess.jwt()),
    )
    .await?;
    Ok(current_id(&v))
}

/// The id in a `sessions/current` answer, if any.
pub fn current_id(v: &Value) -> Option<String> {
    let id = s(v, &["data.session_id"]);
    (!id.is_empty()).then_some(id)
}

/// One saved message: who said it and what.
pub struct Message {
    pub from_person: bool,
    pub text: String,
}

/// The saved messages of one conversation, oldest first.
pub async fn messages(
    http: &reqwest::Client,
    base: &str,
    sess: &Session,
    id: &str,
) -> Result<Vec<Message>, String> {
    let v = send(
        http.get(format!("{}/{id}", base_sessions(base)))
            .bearer_auth(sess.jwt())
            .query(&[("wallet_address", sess.creds.owner_scope().as_str())]),
    )
    .await?;
    Ok(parse_messages(&v))
}

pub fn parse_messages(v: &Value) -> Vec<Message> {
    let data = v.get("data").unwrap_or(v);
    arr(data, &["messages"])
        .iter()
        .map(|m| Message {
            from_person: s(m, &["role", "message_type"]).contains("user"),
            text: s(m, &["content", "text"]),
        })
        .collect()
}

/// Which conversation a chat opens.
#[derive(Debug, Clone, PartialEq)]
pub enum Conversation {
    /// The account's current one (the default in every window).
    Current,
    /// A fresh one; it becomes current.
    New,
    /// This one.
    Id(String),
}

impl Conversation {
    pub fn from_flags(new: bool, session: Option<String>) -> Self {
        match (new, session) {
            (_, Some(id)) if !id.trim().is_empty() => Conversation::Id(id.trim().to_string()),
            (true, _) => Conversation::New,
            _ => Conversation::Current,
        }
    }
}

/// Resolve the conversation to an id. `Current` with none yet answers `None`
/// (the first turn starts one). `New` clears her live memory and starts one,
/// the same fresh start as `ro session new`.
pub async fn open(
    http: &reqwest::Client,
    base: &str,
    sess: &Session,
    conv: &Conversation,
) -> Result<Option<String>, String> {
    match conv {
        Conversation::Id(id) => Ok(Some(id.clone())),
        Conversation::Current => current(http, base, sess).await,
        Conversation::New => {
            clear_live(http, base, sess).await?;
            create(http, base, sess).await.map(Some)
        }
    }
}

/// Wipe Rokha's live conversation memory for this account.
pub async fn clear_live(http: &reqwest::Client, base: &str, sess: &Session) -> Result<i64, String> {
    let v = send(
        http.post(format!(
            "{}/api/agents/rokha-agent/clear",
            base.trim_end_matches('/')
        ))
        .bearer_auth(sess.jwt())
        .json(&json!({})),
    )
    .await?;
    Ok(v.get("cleared_messages")
        .and_then(|n| n.as_i64())
        .unwrap_or(0))
}

pub enum Action {
    Current,
    List,
    Show(String),
    New,
    Resume(String),
    Delete(String),
    Clear,
}

pub async fn run(base: &str, action: Action) -> i32 {
    let sess = match crate::gate::require_lab(base, "ro session").await {
        Ok(s) => s,
        Err(c) => return c,
    };
    let http = crate::api_client::http_client();
    let owner = sess.creds.owner_scope();
    let t = Theme::detect();
    let spin = theme::Spinner::start("working");
    let result: Result<Value, String> = match &action {
        Action::Current => {
            send(
                http.get(format!("{}/current", base_sessions(base)))
                    .bearer_auth(sess.jwt()),
            )
            .await
        }
        Action::List => {
            send(
                http.get(base_sessions(base))
                    .bearer_auth(sess.jwt())
                    .query(&[("wallet_address", owner.as_str()), ("limit", "30")]),
            )
            .await
        }
        Action::Show(id) => {
            send(
                http.get(format!("{}/{id}", base_sessions(base)))
                    .bearer_auth(sess.jwt())
                    .query(&[("wallet_address", owner.as_str())]),
            )
            .await
        }
        Action::Delete(id) => {
            send(
                http.delete(format!("{}/{id}", base_sessions(base)))
                    .bearer_auth(sess.jwt())
                    .query(&[("wallet_address", owner.as_str())]),
            )
            .await
        }
        Action::Resume(id) => {
            send(
                http.post(format!("{}/{id}/resume", base_sessions(base)))
                    .bearer_auth(sess.jwt())
                    .json(&json!({ "wallet_address": owner })),
            )
            .await
        }
        Action::New => match clear_live(&http, base, &sess).await {
            Ok(_) => create(&http, base, &sess)
                .await
                .map(|id| json!({ "session_id": id })),
            Err(e) => Err(e),
        },
        Action::Clear => clear_live(&http, base, &sess)
            .await
            .map(|n| json!({ "cleared_messages": n })),
    };
    spin.stop();
    let v = match result {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{} ro session: {e}", t.warn());
            return 1;
        }
    };
    if render::json_mode() {
        render::print_raw(&v);
        return 0;
    }
    match action {
        Action::Current => match current_id(&v) {
            Some(id) => {
                let title = s(&v, &["data.title"]);
                println!(
                    "{} {} {}",
                    t.check(),
                    t.text(if title.is_empty() {
                        "(untitled)"
                    } else {
                        title.as_str()
                    }),
                    t.faint(&format!("{} · {}", when(&s(&v, &["data.updated_at"])), id))
                );
                println!("  {}", t.faint("ro chat carries it on, in any window"));
            }
            None => println!("  {}", t.dim("No conversation yet. Start one: ro chat")),
        },
        Action::List => {
            let list = arr(&v, &["data"]);
            println!();
            if list.is_empty() {
                println!(
                    "  {}",
                    t.dim("No saved conversations yet. Start one: ro agent")
                );
                println!();
                return 0;
            }
            let rows: Vec<Vec<String>> = list
                .iter()
                .map(|x| {
                    let pinned = x.get("pinned").and_then(|p| p.as_bool()).unwrap_or(false);
                    vec![
                        if pinned {
                            t.amber("★")
                        } else {
                            t.faint("·")
                        },
                        t.dim(&when(&s(x, &["updated_at", "last_activity", "created_at"]))),
                        t.amber(&s(x, &["message_count"])),
                        t.text(&s(x, &["title", "preview", "first_message"])),
                        t.faint(&s(x, &["session_id", "id"])),
                    ]
                })
                .collect();
            print!(
                "{}",
                render::table(&t, &["", "when", "msgs", "conversation", "id"], &rows)
            );
            println!();
            println!(
                "  {}",
                t.faint("ro session show <id> · resume <id> · delete <id> · new · clear")
            );
            println!();
        }
        Action::Show(_) => {
            let data = v.get("data").cloned().unwrap_or(v);
            println!();
            println!("  {}", t.frost(&s(&data, &["title"])));
            println!();
            for m in arr(&data, &["messages"]) {
                let role = s(m, &["role", "message_type"]);
                let text = s(m, &["content", "text"]);
                if role.contains("user") {
                    println!("  {} {}", t.ice_bold("you"), t.text(&text));
                } else {
                    println!("  {} {}", t.seed(), t.text(&text));
                }
                println!();
            }
        }
        Action::New => println!(
            "{} fresh start · Rokha's live memory of you is cleared · session {}",
            t.check(),
            t.faint(&s(&v, &["session_id"]))
        ),
        Action::Resume(id) => println!(
            "{} resumed {} · carry on with: ro chat --session <id>",
            t.check(),
            t.faint(&id)
        ),
        Action::Delete(id) => println!("{} deleted {}", t.check(), t.faint(&id)),
        Action::Clear => println!(
            "{} Rokha's live memory of you is cleared ({} messages). Saved conversations stay.",
            t.check(),
            s(&v, &["cleared_messages"])
        ),
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_current_conversation_reads_or_is_none() {
        assert_eq!(
            current_id(&json!({"success": true, "data": {"session_id": "s1", "title": "t"}})),
            Some("s1".into())
        );
        assert_eq!(
            current_id(&json!({"success": true, "data": {"session_id": null}})),
            None
        );
        assert_eq!(current_id(&json!({})), None);
    }

    #[test]
    fn flags_pick_the_conversation() {
        assert_eq!(Conversation::from_flags(false, None), Conversation::Current);
        assert_eq!(Conversation::from_flags(true, None), Conversation::New);
        assert_eq!(
            Conversation::from_flags(true, Some(" s2 ".into())),
            Conversation::Id("s2".into())
        );
        assert_eq!(
            Conversation::from_flags(false, Some("".into())),
            Conversation::Current
        );
    }

    #[test]
    fn saved_messages_parse_in_order() {
        let m = parse_messages(&json!({"data": {"messages": [
            {"role": "user", "content": "hunt rokha.ai"},
            {"role": "assistant", "content": "Clean."}
        ]}}));
        assert_eq!(m.len(), 2);
        assert!(m[0].from_person && !m[1].from_person);
        assert_eq!(m[1].text, "Clean.");
    }
}
