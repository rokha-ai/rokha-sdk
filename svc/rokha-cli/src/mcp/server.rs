//! `ro mcp serve` — a thin local MCP bridge over stdio.
//!
//! Every JSON-RPC envelope a host (Claude Code, Claude Desktop, any MCP
//! client) writes to stdin is forwarded to the platform's door
//! (`{base}/mcp/jsonrpc`) as the signed-in account, and the answer is written
//! back unchanged. New platform tools appear the moment the server ships them.
//! `--toolset lab,agents` (or `all`) lists more than the core set at connect
//! time; every tool is callable either way.
//!
//! Like the rest of the CLI it needs a signed-in account with the Lab. The
//! check runs once at start; a refusal goes to stderr (hosts show it) and the
//! bridge exits instead of serving a door that would refuse every call.

use crate::mcp::client::Mcp;
use std::io::{self, BufRead, Write};

pub async fn serve(base: &str, toolset: Option<String>) -> i32 {
    let sess = match crate::gate::require_lab(base, "ro mcp serve").await {
        Ok(s) => s,
        Err(code) => return code,
    };
    let mcp = Mcp::new(base, Some(sess.jwt()));
    eprintln!(
        "Rokha MCP bridge → {base} as {} ({})",
        crate::theme::short(&sess.creds.identity.identity),
        toolset
            .as_deref()
            .unwrap_or("core tools listed; all callable")
    );

    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        // Notifications carry no id and MUST NOT be answered; still forwarded
        // so the platform sees the lifecycle.
        let is_notification = req.get("id").is_none();
        let id = req.get("id").cloned().unwrap_or(serde_json::Value::Null);
        let response = match mcp.forward(&req, toolset.as_deref()).await {
            Ok(v) if !v.is_null() => v,
            Ok(_) => continue,
            Err(e) => serde_json::json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32000, "message": format!("Rokha bridge could not reach the platform: {e}") }
            }),
        };
        if is_notification {
            continue;
        }
        if let Ok(out) = serde_json::to_string(&response) {
            let _ = writeln!(stdout, "{out}");
            let _ = stdout.flush();
        }
    }
    0
}
