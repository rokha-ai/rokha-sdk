//! The front door and the upkeep commands.
//!
//! - `ro`          the home screen: the banner, who you are, what to type
//! - `ro plan`     your plan and what is left today (live)
//! - `ro open`     the Lab, the Market, pricing … in your browser
//! - `ro doctor`   check everything and fix what can be fixed here
//! - `ro reset`    forget this machine's sign-in and settings

use crate::config::Config;
use crate::credentials::{self, human_duration};
use crate::gate::{self, Refusal, Session};
use crate::render;
use crate::theme::{self, Theme};
use serde_json::Value;
use std::time::Duration;

fn num(v: &Value, k: &str) -> Option<i64> {
    v.get(k).and_then(|x| x.as_i64())
}

/// The signed-in card: who, the plan, today's runs, the sign-in's clock.
pub fn account_card(t: &Theme, s: &Session) -> String {
    let id = &s.creds.identity;
    let method = match id.auth_method.as_str() {
        "web3_wallet" => "wallet",
        "google" => "Google",
        other => other,
    };
    let mut lines = vec![format!(
        "{}  {}",
        t.frost(&theme::short(&id.identity)),
        t.dim(method)
    )];
    let plan = if s.has_lab() {
        format!("{} {}", t.check(), t.ok(&s.access_label()))
    } else {
        format!("{} {}", t.faint("○"), t.amber(&s.access_label()))
    };
    lines.push(plan);
    let lab = s.lab();
    if let (Some(left), Some(per)) = (num(lab, "runs_left_today"), num(lab, "runs_per_day")) {
        let sch = match (num(lab, "schedules_used"), num(lab, "schedules_cap")) {
            (Some(u), Some(c)) => {
                format!("  {} {}", t.dim("schedules"), t.text(&format!("{u}/{c}")))
            }
            _ => String::new(),
        };
        lines.push(format!(
            "{} {}{sch}",
            t.dim("runs left today"),
            t.text(&format!("{left}/{per}"))
        ));
    }
    if let Some(secs) = s.creds.expires_in() {
        let src = if credentials::Credentials::from_env() {
            " (ROKHA_TOKEN)"
        } else {
            ""
        };
        lines.push(t.faint(&format!("sign-in good for {}{src}", human_duration(secs))));
    }
    t.card("signed in", &lines)
}

/// `ro` with no command.
pub async fn home(base: &str) -> i32 {
    theme::banner("connect to the agent net, from your terminal");
    let t = Theme::detect();
    let spin = theme::Spinner::start("checking your account");
    let got = gate::session(base).await;
    spin.stop();
    match &got {
        Ok(s) => {
            println!("{}", account_card(&t, s));
            if !s.has_lab() {
                println!("{}", gate::upsell_card(&t, "The CLI", s));
            }
        }
        Err(Refusal::NotSignedIn) => {
            let lines = vec![
                t.text("Sign in to start. The CLI comes with Pro."),
                String::new(),
                format!(
                    "{}  {}",
                    t.ice_bold("ro login"),
                    t.dim("sign in through your browser")
                ),
            ];
            println!("{}", t.card("welcome", &lines));
        }
        Err(r) => println!("{}", gate::refusal_card(&t, "ro", r)),
    }
    println!();
    let groups: [(&str, &[(&str, &str)]); 5] = [
        (
            "talk",
            &[
                ("ro agent", "talk with Rokha (streamed, saved)"),
                ("ro ask @handle \"…\"", "one question to any agent"),
                ("ro agents", "who you can talk to"),
            ],
        ),
        (
            "your desk",
            &[
                ("ro desk", "your Desk at a glance"),
                ("ro cards", "its cards · ro card add|move|reply"),
                ("ro seats · ro desks", "agent seats, objectives, your Desks"),
            ],
        ),
        (
            "run",
            &[
                ("ro market <q>", "find rigs, skills, MCP servers, agents"),
                (
                    "ro rig <id> \"input\"",
                    "run a rig for real, get the output",
                ),
                ("ro hunt <link>", "a deep dive on a link, repo or coin"),
            ],
        ),
        (
            "every tool",
            &[
                ("ro tools", "all your tools by toolset"),
                ("ro call <tool> k=v", "call any of them"),
                ("ro mcp install", "plug Rokha into Claude Code / Desktop"),
            ],
        ),
        (
            "upkeep",
            &[
                ("ro plan · ro whoami", "your plan, your sign-in"),
                ("ro session …", "conversations: list, new, clear"),
                ("ro doctor · ro reset", "check and fix · start over"),
            ],
        ),
    ];
    for (title, rows) in groups {
        println!("  {}", t.ice_bold(&title.to_uppercase()));
        for (c, d) in rows {
            println!("    {}  {}", t.frost(&format!("{c:<24}")), t.dim(d));
        }
        println!();
    }
    println!(
        "  {}",
        t.faint("ro help <command> for more · --json on any command for scripts")
    );
    println!();
    0
}

/// `ro plan` — live, signed in; no Lab needed to look.
pub async fn plan(base: &str) -> i32 {
    let t = Theme::detect();
    let spin = theme::Spinner::start("reading your plan");
    let got = gate::session(base).await;
    spin.stop();
    match got {
        Ok(s) => {
            if render::json_mode() {
                render::print_raw(&s.access);
                return 0;
            }
            println!();
            println!("{}", account_card(&t, &s));
            if !s.has_lab() {
                println!("{}", gate::upsell_card(&t, "The CLI", &s));
            } else {
                let lab = s.lab();
                let reset = lab
                    .get("resets")
                    .and_then(|r| r.as_str())
                    .unwrap_or("00:00 UTC");
                let cadence = lab
                    .get("fastest_cadence")
                    .and_then(|r| r.as_str())
                    .unwrap_or("");
                println!(
                    "  {}",
                    t.faint(&format!(
                        "runs reset at {reset} · fastest schedule {cadence}"
                    ))
                );
                println!();
            }
            0
        }
        Err(r) => {
            eprintln!(
                "{}",
                gate::refusal_card(&Theme::detect_err(), "ro plan", &r)
            );
            2
        }
    }
}

/// `ro open [desk|cards|seats|market|pricing|agents|docs|<path>]`
pub fn open(base: &str, target: &str) -> i32 {
    let site = super::lab::site(base);
    let url = match target {
        "desk" | "lab" | "" => format!("{site}/desk"),
        "cards" | "board" => format!("{site}/desk?stage=desk"),
        "seats" | "crew" => format!("{site}/desk?stage=crew"),
        "market" => format!("{site}/market"),
        "agents" => format!("{site}/agents"),
        "pricing" | "plan" => format!("{site}/pricing"),
        "docs" => "https://docs.rokha.ai".into(),
        "profile" => format!("{site}/profile"),
        p if p.starts_with("http://") || p.starts_with("https://") => p.to_string(),
        p => format!("{site}/{}", p.trim_start_matches('/')),
    };
    let t = Theme::detect();
    if super::auth::open_browser(&url) {
        println!("{} opened {}", t.check(), t.ice(&url));
    } else {
        println!("{} {}", t.dim("open this:"), t.ice(&url));
    }
    0
}

/// `ro doctor` — every link in the chain, with the fix for each.
pub async fn doctor(base: &str) -> i32 {
    let t = Theme::detect();
    let mut bad = 0;
    let line = |ok: Option<bool>, what: &str, detail: String| {
        let mark = match ok {
            Some(true) => t.check(),
            Some(false) => t.cross(),
            None => t.warn(),
        };
        println!("  {mark} {}  {}", t.text(&format!("{what:<14}")), detail);
    };
    println!();
    println!("{}", t.rule("ro doctor"));
    println!(
        "  {}",
        t.dim(&format!("ro {} · {}", env!("CARGO_PKG_VERSION"), base))
    );
    println!();

    // 1. Server address sanity.
    let cfg = Config::load();
    if base.contains("localhost") || base.contains("127.0.0.1") {
        line(
            None,
            "server",
            t.amber(&format!("{base} is a local server"))
                + &t.dim("  (ro config set-base-url https://api.rokha.ai to go back)"),
        );
    } else {
        line(Some(true), "server", t.dim(&cfg.erebus_url));
    }

    // 2. Reachable + the contract.
    let http = reqwest::Client::builder()
        .user_agent(crate::api_client::USER_AGENT)
        .timeout(Duration::from_secs(8))
        .build()
        .unwrap_or_default();
    match http.get(format!("{base}/api/schema/version")).send().await {
        Ok(r) if r.status().is_success() => {
            let v: Value = r.json().await.unwrap_or(Value::Null);
            let sv = v.get("version").and_then(|x| x.as_str()).unwrap_or("?");
            if sv == crate::api_client::SCHEMA_VERSION {
                line(Some(true), "reachable", t.dim(&format!("contract {sv}")));
            } else {
                bad += 1;
                line(
                    None,
                    "reachable",
                    t.amber(&format!(
                        "server {sv}, CLI {}",
                        crate::api_client::SCHEMA_VERSION
                    )) + &t.dim("  update: brew upgrade rokha · npm i -g @rokha_ai/cli"),
                );
            }
        }
        Ok(r) => {
            bad += 1;
            line(
                Some(false),
                "reachable",
                t.err(&format!("HTTP {}", r.status().as_u16())),
            );
        }
        Err(e) => {
            bad += 1;
            line(
                Some(false),
                "reachable",
                t.err(&theme::trunc(&e.to_string(), 70)),
            );
        }
    }

    // 3. The credentials file.
    if credentials::Credentials::from_env() {
        line(
            None,
            "sign-in file",
            t.dim("ROKHA_TOKEN is set; it wins over the file"),
        );
    } else if credentials::credentials_path().exists() {
        if credentials::file_too_open() {
            match credentials::tighten() {
                Ok(()) => line(
                    Some(true),
                    "sign-in file",
                    t.ok("was readable by others; fixed (0600)"),
                ),
                Err(e) => {
                    bad += 1;
                    line(
                        Some(false),
                        "sign-in file",
                        t.err(&format!("readable by others; chmod 600 failed: {e}")),
                    );
                }
            }
        } else {
            line(Some(true), "sign-in file", t.dim("owner-only"));
        }
    }

    // 4. Sign-in, the Lab, renewal.
    match gate::session(base).await {
        Ok(s) => {
            let left = s.creds.expires_in().unwrap_or(i64::MAX);
            line(
                Some(true),
                "signed in",
                t.dim(&format!(
                    "{} · good for {}",
                    theme::short(&s.creds.identity.identity),
                    human_duration(left)
                )),
            );
            if left < super::auth::RENEW_WITHIN && !credentials::Credentials::from_env() {
                match super::auth::renew(base, &s.creds).await {
                    Ok(_) => line(Some(true), "renewed", t.ok("sign-in renewed")),
                    Err(e) => line(None, "renewed", t.amber(&e)),
                }
            }
            if s.has_lab() {
                line(Some(true), "plan", t.ok(&s.access_label()));
            } else {
                bad += 1;
                line(
                    Some(false),
                    "plan",
                    t.amber("Pro is not on this account")
                        + &t.dim(&format!("  {}", gate::PRICING_URL)),
                );
            }
            // 5. The MCP door answers as this account.
            let mcp = crate::mcp::client::Mcp::new(base, Some(s.jwt()));
            match mcp.call("subscription_status", serde_json::json!({})).await {
                Ok(o) if !o.is_error => line(Some(true), "MCP door", t.dim("answers as you")),
                Ok(o) => {
                    bad += 1;
                    line(
                        Some(false),
                        "MCP door",
                        t.err(&theme::trunc(&o.message(), 70)),
                    );
                }
                Err(e) => {
                    bad += 1;
                    line(Some(false), "MCP door", t.err(&theme::trunc(&e, 70)));
                }
            }
        }
        Err(Refusal::NotSignedIn) => {
            bad += 1;
            line(
                Some(false),
                "signed in",
                t.amber("no") + &t.dim("  ro login"),
            );
        }
        Err(Refusal::Expired) => {
            bad += 1;
            line(
                Some(false),
                "signed in",
                t.amber("expired") + &t.dim("  ro login"),
            );
        }
        Err(Refusal::Revoked) => {
            bad += 1;
            line(
                Some(false),
                "signed in",
                t.amber("refused by this server") + &t.dim("  ro login, or check the server above"),
            );
        }
        Err(Refusal::Unreachable(e)) => {
            bad += 1;
            line(Some(false), "signed in", t.err(&theme::trunc(&e, 60)));
        }
    }

    // 6. Voice + browser control (optional extras).
    match http.get(format!("{base}/api/voice/health")).send().await {
        Ok(r) if r.status().is_success() => line(
            Some(true),
            "voice",
            t.dim("the server's voice is up · ro voice"),
        ),
        _ => line(None, "voice", t.dim("the server's voice is not answering")),
    }
    let chrome = crate::browser::chrome_path();
    match chrome {
        Some(p) => line(
            Some(true),
            "browser",
            t.dim(&format!("Chrome at {p} · ro agent --browser")),
        ),
        None => line(
            None,
            "browser",
            t.dim("no Chrome found (only needed for --browser)"),
        ),
    }

    // 7. MCP hosts: is Rokha plugged in, and on which sign-in?
    for (ok, what, detail) in hosts().await {
        line(ok, what, detail);
    }
    println!();
    if bad == 0 {
        println!("  {}", t.ok("All good."));
    } else {
        println!(
            "  {}",
            t.amber(&format!(
                "{bad} thing{} to fix above.",
                if bad == 1 { "" } else { "s" }
            ))
        );
    }
    println!();
    if bad == 0 {
        0
    } else {
        1
    }
}

/// `ro reset` — sign out and forget this machine's settings.
pub fn reset(yes: bool) -> i32 {
    let t = Theme::detect();
    let home = credentials::rokha_home();
    let targets = [
        (credentials::credentials_path(), "your sign-in"),
        (Config::config_path(), "your settings (server address)"),
        (credentials::anon_session_path(), "the old anonymous id"),
    ];
    let present: Vec<&(std::path::PathBuf, &str)> =
        targets.iter().filter(|(p, _)| p.exists()).collect();
    if present.is_empty() {
        println!(
            "{} nothing to reset in {}",
            t.check(),
            t.dim(&home.display().to_string())
        );
        return 0;
    }
    println!();
    println!("  {}", t.text("This forgets, on this machine:"));
    for (p, what) in &present {
        println!(
            "    {} {}  {}",
            t.faint("·"),
            t.text(what),
            t.faint(&p.display().to_string())
        );
    }
    println!(
        "  {}",
        t.dim("Your account, Desks, rigs and conversations on the server are untouched.")
    );
    if !yes {
        print!("  {} ", t.amber("Go ahead? [y/N]"));
        let _ = std::io::Write::flush(&mut std::io::stdout());
        let mut answer = String::new();
        let _ = std::io::stdin().read_line(&mut answer);
        if !matches!(answer.trim().to_lowercase().as_str(), "y" | "yes") {
            println!("  {}", t.dim("Left as it was."));
            return 1;
        }
    }
    let mut failed = false;
    for (p, what) in present {
        if let Err(e) = std::fs::remove_file(p) {
            failed = true;
            eprintln!("  {} could not remove {what}: {e}", t.warn());
        }
    }
    if failed {
        1
    } else {
        println!(
            "  {} reset. Start again with {}",
            t.check(),
            t.ice_bold("ro login")
        );
        0
    }
}

/// Run a host CLI with a cap, returning its combined output.
async fn run_capped(cmd: &str, args: &[&str]) -> Option<String> {
    let fut = tokio::process::Command::new(cmd)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output();
    match tokio::time::timeout(Duration::from_secs(20), fut).await {
        Ok(Ok(o)) => Some(format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        )),
        _ => None,
    }
}

#[derive(Debug, PartialEq)]
pub enum HostLink {
    Bridge,
    Remote,
    None,
}

/// How one host reaches Rokha, read from the host's own config: through the
/// `ro` bridge (this machine's `ro login`), straight to the remote door (the
/// host's own OAuth sign-in), or not at all.
pub fn classify_host_entry(text: &str) -> HostLink {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if text.contains("mcp serve") || compact.contains(r#""mcp","serve""#) {
        HostLink::Bridge
    } else if text.contains("rokha.ai/mcp") {
        HostLink::Remote
    } else {
        HostLink::None
    }
}

async fn hosts() -> Vec<(Option<bool>, &'static str, String)> {
    let t = Theme::detect();
    let mut out = Vec::new();
    let describe = |l: &HostLink| match l {
        HostLink::Bridge => t.dim("rokha through ro: your ro sign-in"),
        HostLink::Remote => t.dim("rokha (remote): signs in on its own, same account"),
        HostLink::None => t.dim("an entry named rokha that points elsewhere"),
    };
    if which("claude") {
        let mut links = Vec::new();
        for name in ["rokha", "plugin:rokha:rokha"] {
            if let Some(text) = run_capped("claude", &["mcp", "get", name]).await {
                if !text.contains("No MCP server named") {
                    links.push(classify_host_entry(&text));
                }
            }
        }
        match links.len() {
            0 => out.push((
                None,
                "Claude Code",
                t.dim("Rokha not connected · ro mcp install claude-code"),
            )),
            1 => out.push((Some(true), "Claude Code", describe(&links[0]))),
            _ => out.push((
                None,
                "Claude Code",
                t.amber("two rokha servers (ro bridge + the plugin)")
                    + &t.dim("  keep one: claude mcp remove rokha -s user, or disable the plugin"),
            )),
        }
    }
    if let Some(path) = crate::mcp::install::desktop_config() {
        if let Ok(body) = std::fs::read_to_string(&path) {
            let entry = serde_json::from_str::<Value>(&body)
                .ok()
                .and_then(|v| v.pointer("/mcpServers/rokha").cloned());
            match entry {
                Some(e) => out.push((
                    Some(true),
                    "Claude Desktop",
                    describe(&classify_host_entry(&e.to_string())),
                )),
                None => out.push((
                    None,
                    "Claude Desktop",
                    t.dim("Rokha not connected · ro mcp install claude-desktop"),
                )),
            }
        }
    }
    out
}

fn which(cmd: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_entries_say_which_sign_in_they_use() {
        let bridge = "rokha:\n  Type: stdio\n  Command: /usr/local/bin/ro\n  Args: mcp serve\n";
        assert_eq!(classify_host_entry(bridge), HostLink::Bridge);
        let desktop = r#"{"command":"/usr/local/bin/ro","args":["mcp","serve"]}"#;
        assert_eq!(classify_host_entry(desktop), HostLink::Bridge);
        let remote = "plugin:rokha:rokha:\n  Type: http\n  URL: https://rokha.ai/mcp/jsonrpc\n";
        assert_eq!(classify_host_entry(remote), HostLink::Remote);
        assert_eq!(classify_host_entry("something else"), HostLink::None);
    }
}
