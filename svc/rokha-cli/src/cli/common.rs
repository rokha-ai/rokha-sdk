//! Shared plumbing for the value commands: the Lab gate + an MCP client in
//! one step, and one way to call a tool and report a refusal.

use crate::gate::{self, Session};
use crate::mcp::client::{Mcp, ToolOut};
use crate::render;
use crate::theme::{Spinner, Theme};
use serde_json::Value;

pub struct Lab {
    pub session: Session,
    pub mcp: Mcp,
}

/// Gate on sign-in + the Lab, then hand back a signed MCP client.
pub async fn lab(base: &str, feature: &str) -> Result<Lab, i32> {
    let session = gate::require_lab(base, feature).await?;
    let mcp = Mcp::new(base, Some(session.jwt()));
    Ok(Lab { session, mcp })
}

impl Lab {
    /// Call a tool with a spinner. A transport failure or an error-shaped
    /// answer is printed (loudly, with the way up when it is a limit) and
    /// becomes exit code 1.
    pub async fn call(&self, tool: &str, args: Value, waiting: &str) -> Result<Value, i32> {
        let spin = Spinner::start(waiting);
        let got = self.mcp.call(tool, args).await;
        spin.stop();
        match got {
            Ok(out) if !out.is_error && !refusal_shaped(&out.value) => Ok(out.value),
            Ok(out) => {
                report_refusal(tool, &out);
                Err(1)
            }
            Err(e) => {
                let t = Theme::detect_err();
                eprintln!("{} {tool}: {e}", t.warn());
                Err(1)
            }
        }
    }
}

/// Some tools answer a refusal as a normal result: `{ok:false, …}` or
/// `{error: …}` with no data.
fn refusal_shaped(v: &Value) -> bool {
    v.get("ok").and_then(|o| o.as_bool()) == Some(false)
        || (v.get("error").is_some() && v.get("data").is_none() && v.get("success").is_none())
}

pub fn report_refusal(tool: &str, out: &ToolOut) {
    if render::json_mode() {
        render::print_raw(&out.value);
        return;
    }
    let t = Theme::detect_err();
    eprintln!("{} {}", t.warn(), t.text(&out.message()));
    let code = render::s(&out.value, &["code", "error", "refused"]);
    let lower = format!("{code} {}", out.message()).to_lowercase();
    if lower.contains("person_only") || lower.contains("pinned") || lower.contains("not_yours") {
        eprintln!(
            "  {}",
            t.dim("The CLI works the board as an agent hand, so this move is yours to make in the Lab (ro open desk).")
        );
        eprintln!(
            "  {}",
            t.dim("Or ask for it: ro card propose <id> <column> \"why\"")
        );
    } else if lower.contains("purchase_required") || lower.contains("402") {
        eprintln!(
            "  {}",
            t.dim(
                "This one is paid. `ro call product_get id=<product>` shows the price and packs."
            )
        );
    } else if [
        "limit",
        "quota",
        "spent",
        "allowance",
        "ladder",
        "studio_required",
    ]
    .iter()
    .any(|w| lower.contains(w))
    {
        eprintln!(
            "  {}",
            t.dim(
                "That is an allowance limit. It resets at 00:00 UTC; `ro plan` shows what is left."
            )
        );
    }
    let _ = tool;
}

/// Print a value: raw JSON under `--json`, else the given human renderer.
pub fn show(v: &Value, human: impl FnOnce(&Theme, &Value)) {
    if render::json_mode() {
        render::print_raw(v);
    } else {
        human(&Theme::detect(), v);
    }
}

/// The colored-JSON fallback renderer.
pub fn show_json(t: &Theme, v: &Value) {
    println!("{}", render::json(t, v, 600));
}
