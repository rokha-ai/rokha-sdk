//! A tiny MCP client over the platform door (`{base}/mcp/jsonrpc`).
//!
//! Everything the account and its agents can do is an MCP tool on the
//! platform (229 at the time of writing, in toolsets core · build · agents ·
//! sell · lab · signet · tasks · about). `ro call` reaches any of them by
//! name; the friendlier commands (`ro board`, `ro hunt`, `ro rig` …) are thin
//! wrappers over the same call. Tools are callable whether or not their
//! toolset is listed, so calls never pass a toolset; listing does.

use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub struct Mcp {
    http: reqwest::Client,
    base: String,
    jwt: Option<String>,
}

/// One tool call's answer: the parsed payload (JSON when the tool answered
/// JSON text, else a string) and whether the tool flagged it as an error.
#[derive(Debug, Clone)]
pub struct ToolOut {
    pub is_error: bool,
    pub value: Value,
}

impl ToolOut {
    /// The human message of an error-shaped answer.
    pub fn message(&self) -> String {
        match &self.value {
            Value::String(s) => s.clone(),
            v => v
                .get("message")
                .or_else(|| v.get("error"))
                .and_then(|m| m.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| v.to_string()),
        }
    }
}

impl Mcp {
    pub fn new(base: &str, jwt: Option<&str>) -> Self {
        Self {
            http: crate::api_client::http_client(),
            base: base.trim_end_matches('/').to_string(),
            jwt: jwt.map(str::to_string),
        }
    }

    pub fn url(&self, toolset: Option<&str>) -> String {
        match toolset {
            Some(ts) if !ts.is_empty() => format!("{}/mcp/jsonrpc?toolset={ts}", self.base),
            _ => format!("{}/mcp/jsonrpc", self.base),
        }
    }

    async fn rpc(
        &self,
        method: &str,
        params: Value,
        toolset: Option<&str>,
    ) -> Result<Value, String> {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let mut req = self
            .http
            .post(self.url(toolset))
            .header(
                reqwest::header::ACCEPT,
                "application/json, text/event-stream",
            )
            .json(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        if let Some(t) = &self.jwt {
            req = req.bearer_auth(t);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("could not reach the platform: {e}"))?;
        let status = resp.status().as_u16();
        let sse = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.contains("event-stream"))
            .unwrap_or(false);
        let body = resp.text().await.map_err(|e| format!("read failed: {e}"))?;
        if status == 401 {
            return Err("the server refused this sign-in (run `ro login`)".into());
        }
        let envelope = parse_envelope(&body, sse)
            .ok_or_else(|| format!("HTTP {status}: {}", crate::theme::trunc(body.trim(), 200)))?;
        if let Some(err) = envelope.get("error") {
            let msg = err
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("MCP error");
            return Err(msg.to_string());
        }
        Ok(envelope.get("result").cloned().unwrap_or(Value::Null))
    }

    /// Call one tool by name.
    pub async fn call(&self, name: &str, args: Value) -> Result<ToolOut, String> {
        let result = self
            .rpc(
                "tools/call",
                json!({ "name": name, "arguments": args }),
                None,
            )
            .await?;
        Ok(tool_out(&result))
    }

    /// List the tools a toolset carries (`core` by default; `all` = every one).
    pub async fn list(&self, toolset: Option<&str>) -> Result<Vec<Value>, String> {
        let mut out = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..20 {
            let params = match &cursor {
                Some(c) => json!({ "cursor": c }),
                None => json!({}),
            };
            let r = self.rpc("tools/list", params, toolset).await?;
            if let Some(tools) = r.get("tools").and_then(|t| t.as_array()) {
                out.extend(tools.iter().cloned());
            }
            cursor = r
                .get("nextCursor")
                .and_then(|c| c.as_str())
                .filter(|c| !c.is_empty())
                .map(str::to_string);
            if cursor.is_none() {
                break;
            }
        }
        Ok(out)
    }

    /// Forward a raw JSON-RPC envelope (the stdio bridge). The answer comes
    /// back as the server's envelope, unchanged.
    pub async fn forward(&self, envelope: &Value, toolset: Option<&str>) -> Result<Value, String> {
        let mut req = self
            .http
            .post(self.url(toolset))
            .header(
                reqwest::header::ACCEPT,
                "application/json, text/event-stream",
            )
            .json(envelope);
        if let Some(t) = &self.jwt {
            req = req.bearer_auth(t);
        }
        let resp = req.send().await.map_err(|e| e.to_string())?;
        let sse = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.contains("event-stream"))
            .unwrap_or(false);
        let status = resp.status().as_u16();
        let body = resp.text().await.map_err(|e| e.to_string())?;
        if body.trim().is_empty() {
            return Ok(Value::Null);
        }
        parse_envelope(&body, sse).ok_or_else(|| format!("HTTP {status}"))
    }
}

/// A JSON-RPC envelope from a plain JSON body or the last `data:` frame of an
/// SSE body.
fn parse_envelope(body: &str, sse: bool) -> Option<Value> {
    if !sse {
        if let Ok(v) = serde_json::from_str::<Value>(body) {
            return Some(v);
        }
    }
    body.lines()
        .rev()
        .filter_map(|l| l.strip_prefix("data:"))
        .filter_map(|d| serde_json::from_str::<Value>(d.trim()).ok())
        .find(|v| v.get("result").is_some() || v.get("error").is_some())
}

fn tool_out(result: &Value) -> ToolOut {
    let is_error = result
        .get("isError")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if let Some(sc) = result.get("structuredContent").filter(|v| !v.is_null()) {
        return ToolOut {
            is_error,
            value: sc.clone(),
        };
    }
    let text: String = result
        .get("content")
        .and_then(|c| c.as_array())
        .map(|parts| {
            parts
                .iter()
                .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    let value = serde_json::from_str::<Value>(&text).unwrap_or(Value::String(text));
    ToolOut { is_error, value }
}

/// Turn `key=value` words into tool arguments. Values that read as JSON
/// (numbers, true/false, null, objects, arrays, quoted strings) are typed;
/// everything else is a string. `key:=raw` forces raw JSON.
pub fn args_from_pairs(pairs: &[String]) -> Result<Value, String> {
    let mut map = serde_json::Map::new();
    for p in pairs {
        if let Some((k, raw)) = p.split_once(":=") {
            let v: Value = serde_json::from_str(raw).map_err(|e| format!("{k}: not JSON ({e})"))?;
            map.insert(k.to_string(), v);
            continue;
        }
        let (k, v) = p
            .split_once('=')
            .ok_or_else(|| format!("'{p}' is not key=value"))?;
        if k.is_empty() {
            return Err(format!("'{p}' has no key"));
        }
        let typed = match v {
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            "null" => Value::Null,
            _ => match serde_json::from_str::<Value>(v) {
                Ok(n @ Value::Number(_)) => n,
                Ok(o @ Value::Object(_)) | Ok(o @ Value::Array(_)) => o,
                _ => Value::String(v.to_string()),
            },
        };
        map.insert(k.to_string(), typed);
    }
    Ok(Value::Object(map))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_are_typed_sensibly() {
        let v = args_from_pairs(&[
            "q=hunt".into(),
            "limit=3".into(),
            "wait=true".into(),
            "ids=[\"a\"]".into(),
            "raw:=\"7\"".into(),
            "phrase=two words".into(),
        ])
        .unwrap();
        assert_eq!(v["q"], "hunt");
        assert_eq!(v["limit"], 3);
        assert_eq!(v["wait"], true);
        assert_eq!(v["ids"][0], "a");
        assert_eq!(v["raw"], "7");
        assert_eq!(v["phrase"], "two words");
        assert!(args_from_pairs(&["nokey".into()]).is_err());
    }

    #[test]
    fn tool_text_parses_to_json_and_errors_surface() {
        let r = json!({"content":[{"type":"text","text":"{\"ok\":true}"}],"isError":false});
        let o = tool_out(&r);
        assert_eq!(o.value["ok"], true);
        let r = json!({"content":[{"type":"text","text":"nope"}],"isError":true});
        let o = tool_out(&r);
        assert!(o.is_error);
        assert_eq!(o.message(), "nope");
    }

    #[test]
    fn sse_bodies_yield_the_last_envelope() {
        let body = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"x\":1}}\n\n";
        assert_eq!(parse_envelope(body, true).unwrap()["result"]["x"], 1);
    }
}
