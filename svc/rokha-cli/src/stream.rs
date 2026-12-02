//! Thin SSE client for the Rokha agent's streaming chat door.
//!
//! Public/private split: this file carries NO intelligence. It POSTs a message
//! to `/api/agents/rokha-agent/chat/stream[/public]`, parses the Server-Sent
//! Events the platform emits, and hands each one to a callback. The agent brain
//! — tool loop, personality, billing — all runs server-side. We just carry the
//! bytes and render.
//!
//! Event shapes (mirrors `rokha-agents` `stream_chat_turn`):
//!   content_start  {}                         — a reply segment begins
//!   content_delta  { "text": "…" }            — a live token
//!   tool_start     { "tool": "…" }            — the loop invoked a tool
//!   tool_result    { "tool", "error", "latency_ms" }
//!   content        { …full ChatResponse… }    — canonical final turn (old
//!                                                clients handle only this)
//!   error          { "message", "status" }    — failure after the stream opened
//!   done           {}                          — end of turn

use futures_util::StreamExt;

#[derive(Debug, Clone)]
pub enum ChatEvent {
    ContentStart,
    ContentDelta { text: String },
    ToolStart { tool: String },
    ToolResult { tool: String, error: Option<String> },
    Content { json: serde_json::Value },
    Error { message: String, status: u64 },
    Done,
}

/// Extract the agent's `ui_directives` (HUD steering) from a `content` event
/// payload, if any — `metadata.ui_directives`. Returns `None` when absent or
/// empty. The browser-control plane forwards these into the page.
pub fn ui_directives(content_json: &serde_json::Value) -> Option<serde_json::Value> {
    let dirs = content_json.get("metadata")?.get("ui_directives")?;
    if dirs.as_array().map(|a| a.is_empty()).unwrap_or(true) {
        return None;
    }
    Some(dirs.clone())
}

/// Extract the canonical reply text from a `content` event payload. The authed
/// door returns `response`; the public door returns `content`.
pub fn content_text(json: &serde_json::Value) -> String {
    json.get("content")
        .and_then(|v| v.as_str())
        .or_else(|| json.get("response").and_then(|v| v.as_str()))
        .or_else(|| json.get("message").and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_string()
}

/// Stream one chat turn. Sends `{message, user_context:{session_id?}}` — erebus
/// stamps the real identity/tier onto `user_context` from the verified JWT, so
/// we never assert it. `session_id` names the saved conversation the turn
/// belongs to, so the person's other windows (the Lab, the phone) can follow
/// it; the server checks it is the caller's own. Calls `on_event` for every parsed SSE frame. Returns `Err` only on
/// a transport/HTTP failure that prevents the stream from opening; once the
/// stream is open, server-side failures arrive as a `ChatEvent::Error`.
pub async fn stream_chat<F: FnMut(ChatEvent)>(
    http: &reqwest::Client,
    base_url: &str,
    jwt: Option<&str>,
    agent: &str,
    message: &str,
    session_id: Option<&str>,
    mut on_event: F,
) -> Result<(), String> {
    let url = format!(
        "{}{}",
        base_url.trim_end_matches('/'),
        stream_path(agent, jwt.is_some())
    );

    let mut req = http
        .post(&url)
        .header(reqwest::header::ACCEPT, "text/event-stream")
        .json(&turn_body(message, session_id));
    if let Some(token) = jwt {
        req = req.bearer_auth(token);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("request failed: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        // Read the body for a server message (limit err), then surface it.
        let body = resp.text().await.unwrap_or_default();
        let msg = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| {
                v.get("message")
                    .or_else(|| v.get("error"))
                    .and_then(|m| m.as_str())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| body.lines().next().unwrap_or("").to_string());
        return Err(format!("HTTP {}: {}", status.as_u16(), msg));
    }

    let mut stream = resp.bytes_stream();
    let mut buf = String::new();

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| format!("stream read failed: {e}"))?;
        buf.push_str(&String::from_utf8_lossy(&bytes));

        // SSE records are separated by a blank line. Process every complete one.
        for record in drain_records(&mut buf) {
            if let Some(evt) = parse_record(&record) {
                let done = matches!(evt, ChatEvent::Done);
                on_event(evt);
                if done {
                    return Ok(());
                }
            }
        }
    }
    Ok(())
}

/// A UUID-shaped id (36 chars, hex and dashes in the 8-4-4-4-12 places).
pub fn is_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// The runs a turn started, so the terminal can print each as a link: every
/// `run_id` / `trace_id` in the turn's payload, an `expand_trace` directive's
/// id, and any `/run/<id>` already in the reply. UUID-shaped only, first five,
/// no repeats.
pub fn trace_ids(content_json: &serde_json::Value, reply: &str) -> Vec<String> {
    fn walk(v: &serde_json::Value, depth: usize, out: &mut Vec<String>) {
        if depth > 8 || out.len() >= 5 {
            return;
        }
        match v {
            serde_json::Value::Object(m) => {
                let expand = m.values().any(|x| x.as_str() == Some("expand_trace"));
                for (k, x) in m {
                    let take = matches!(k.as_str(), "run_id" | "trace_id")
                        || (expand && matches!(k.as_str(), "id" | "target" | "value"));
                    if take {
                        if let Some(id) = x.as_str().filter(|s| is_uuid(s)) {
                            push(out, id);
                        }
                    }
                    walk(x, depth + 1, out);
                }
            }
            serde_json::Value::Array(a) => {
                for x in a {
                    walk(x, depth + 1, out);
                }
            }
            _ => {}
        }
    }
    fn push(out: &mut Vec<String>, id: &str) {
        let id = id.to_ascii_lowercase();
        if out.len() < 5 && !out.contains(&id) {
            out.push(id);
        }
    }
    let mut out = Vec::new();
    walk(content_json, 0, &mut out);
    for (i, _) in reply.match_indices("/run/") {
        if let Some(id) = reply.get(i + 5..i + 41).filter(|s| is_uuid(s)) {
            push(&mut out, id);
        }
    }
    out
}

/// A run's page on the site.
pub fn run_link(base: &str, id: &str) -> String {
    format!("{}/run/{id}", crate::cli::lab::site(base))
}

/// The chat body. `user_context` carries only the conversation id; every
/// identity field is stamped by the server from the token.
pub fn turn_body(message: &str, session_id: Option<&str>) -> serde_json::Value {
    let mut ctx = serde_json::Map::new();
    if let Some(id) = session_id.filter(|s| !s.trim().is_empty()) {
        ctx.insert("session_id".into(), serde_json::Value::String(id.into()));
    }
    serde_json::json!({ "message": message, "user_context": ctx })
}

/// The streaming door for an agent: Rokha's own, or any published agent's
/// (`@handle` or `handle`), which streams the same event shapes.
pub fn stream_path(agent: &str, authed: bool) -> String {
    let h = agent.trim_start_matches('@');
    let h = if h.is_empty() || h == "rokha" || h == "rokha_agent" {
        "rokha-agent"
    } else {
        h
    };
    let h: String = h
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if h == "rokha-agent" && !authed {
        "/api/agents/rokha-agent/chat/stream/public".into()
    } else {
        format!("/api/agents/{h}/chat/stream")
    }
}

/// Split one SSE record (already cut on the blank-line boundary) into its
/// event name and its data. Handles multi-line `data:` per the SSE spec, a
/// `\r\n` line end, and the keep-alive comment frames (`:`), which carry no
/// event and answer `None`.
pub fn sse_fields(record: &str) -> Option<(String, String)> {
    let mut name: Option<String> = None;
    let mut data = String::new();
    for line in record.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some(rest) = line.strip_prefix("event:") {
            name = Some(rest.trim().to_string());
        } else if let Some(rest) = line.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(rest.strip_prefix(' ').unwrap_or(rest));
        }
    }
    name.map(|n| (n, data))
}

/// Cut every complete record out of `buf` (records end at a blank line;
/// `\r\n` line ends are folded first). What is left is a partial record.
pub fn drain_records(buf: &mut String) -> Vec<String> {
    if buf.contains('\r') {
        *buf = buf.replace("\r\n", "\n");
    }
    let mut out = Vec::new();
    while let Some(idx) = buf.find("\n\n") {
        out.push(buf[..idx].to_string());
        buf.drain(..idx + 2);
    }
    out
}

/// Parse one SSE record into a `ChatEvent`.
fn parse_record(record: &str) -> Option<ChatEvent> {
    let (name, data) = sse_fields(record)?;
    let name = name.as_str();
    let val = serde_json::from_str::<serde_json::Value>(&data).unwrap_or(serde_json::Value::Null);
    match name {
        "content_start" => Some(ChatEvent::ContentStart),
        "content_delta" => Some(ChatEvent::ContentDelta {
            text: val
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
        }),
        "tool_start" => Some(ChatEvent::ToolStart {
            tool: val
                .get("tool")
                .and_then(|v| v.as_str())
                .unwrap_or("?")
                .to_string(),
        }),
        "tool_result" => Some(ChatEvent::ToolResult {
            tool: val
                .get("tool")
                .and_then(|v| v.as_str())
                .unwrap_or("?")
                .to_string(),
            error: val
                .get("error")
                .and_then(|v| v.as_str())
                .map(str::to_string),
        }),
        "content" => Some(ChatEvent::Content { json: val }),
        "error" => Some(ChatEvent::Error {
            message: val
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("stream error")
                .to_string(),
            status: val.get("status").and_then(|v| v.as_u64()).unwrap_or(0),
        }),
        "done" => Some(ChatEvent::Done),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_handles_map_to_their_stream_door() {
        assert_eq!(
            stream_path("rokha", true),
            "/api/agents/rokha-agent/chat/stream"
        );
        assert_eq!(
            stream_path("@openindex", true),
            "/api/agents/openindex/chat/stream"
        );
        assert_eq!(
            stream_path("../admin", true),
            "/api/agents/admin/chat/stream"
        );
    }

    #[test]
    fn sse_records_parse() {
        match parse_record("event: content_delta\ndata: {\"text\":\"hi\"}") {
            Some(ChatEvent::ContentDelta { text }) => assert_eq!(text, "hi"),
            other => panic!("{other:?}"),
        }
        assert!(parse_record(": keep-alive").is_none());
    }

    #[test]
    fn sse_fields_join_data_lines_and_skip_comments() {
        assert_eq!(
            sse_fields("event: chat_turn\r\ndata: {\"a\":\ndata: 1}"),
            Some(("chat_turn".into(), "{\"a\":\n1}".into()))
        );
        assert_eq!(sse_fields(": ping"), None);
        assert_eq!(sse_fields("data: {}"), None);
    }

    #[test]
    fn records_drain_across_chunks_and_crlf() {
        let mut buf = String::from("event: hello\r\ndata: {}\r\n\r\n: ping\n\nevent: board");
        let got = drain_records(&mut buf);
        assert_eq!(got.len(), 2);
        assert_eq!(sse_fields(&got[0]).unwrap().0, "hello");
        assert_eq!(buf, "event: board");
        buf.push_str("_changed\ndata: {}\n\n");
        let got = drain_records(&mut buf);
        assert_eq!(sse_fields(&got[0]).unwrap().0, "board_changed");
        assert!(buf.is_empty());
    }

    #[test]
    fn the_turn_body_carries_only_the_conversation() {
        let b = turn_body("hi", Some("s-1"));
        assert_eq!(b["user_context"], serde_json::json!({"session_id": "s-1"}));
        assert_eq!(turn_body("hi", None)["user_context"], serde_json::json!({}));
        assert_eq!(
            turn_body("hi", Some(" "))["user_context"],
            serde_json::json!({})
        );
    }

    #[test]
    fn traces_come_from_the_payload_and_the_reply() {
        let a = "0b8f2c1e-1111-4a2b-9c3d-aaaaaaaaaaaa";
        let b = "0B8F2C1E-2222-4A2B-9C3D-BBBBBBBBBBBB";
        let c = "0b8f2c1e-3333-4a2b-9c3d-cccccccccccc";
        let v = serde_json::json!({
            "metadata": {
                "tool_calls": [{"result": {"run_id": a, "status": "success"}}],
                "ui_directives": [{"action": "expand_trace", "id": b}],
                "other": {"run_id": "not-a-uuid"}
            }
        });
        let reply = format!("done: https://rokha.ai/run/{c} and again /run/{a}");
        assert_eq!(
            trace_ids(&v, &reply),
            vec![a.to_string(), b.to_ascii_lowercase(), c.to_string()]
        );
        assert!(trace_ids(&serde_json::json!({}), "no runs").is_empty());
    }

    #[test]
    fn run_links_point_at_the_site() {
        let id = "0b8f2c1e-1111-4a2b-9c3d-aaaaaaaaaaaa";
        assert_eq!(
            run_link("https://api.rokha.ai/", id),
            format!("https://rokha.ai/run/{id}")
        );
        assert_eq!(
            run_link("http://localhost:3000", id),
            format!("http://localhost:3000/run/{id}")
        );
    }
}
