//! `ro agent` — the interactive REPL, with Rokha or any agent on the server.
//!
//! It streams the same server-side agent you get in the browser (model,
//! personality, tool loop, memory, billing); we render tokens and tool events.
//! `--with <handle>` talks to another agent (`@openindex`, `@sid`, yours), and
//! `/with` switches mid-session. Slash commands reach the Lab without leaving
//! the conversation. Conversations with Rokha are saved as sessions, so they
//! show in your history on the site too.
//!
//! One Rokha, every window: `ro chat` (and `ro agent`) open the account's
//! current conversation, the same one the Lab and the phone open, and every
//! turn names it (`user_context.session_id`). While the chat is open it
//! listens on `/api/me/live`, so a turn taken on the phone, in the Lab or by
//! an outside agent prints here, dimmed, with where it came from. Runs a turn
//! started print as links to their pages.

use super::session::Conversation;
use crate::api_client::RokhaClient;
use crate::gate::Session;
use crate::live::LiveEvent;
use crate::stream::{self, ChatEvent};
use crate::theme::{self, Theme};
use std::cell::{Cell, RefCell};
use std::io::Write;
use tokio::io::{AsyncBufReadExt, BufReader};

pub fn is_rokha(agent: &str) -> bool {
    matches!(
        agent.trim_start_matches('@'),
        "" | "rokha" | "rokha-agent" | "rokha_agent"
    )
}

pub fn display_name(agent: &str) -> String {
    if is_rokha(agent) {
        "Rokha".into()
    } else {
        format!("@{}", agent.trim_start_matches('@'))
    }
}

pub async fn repl(
    client: &RokhaClient,
    use_browser: bool,
    with: Option<String>,
    conv: Conversation,
    feature: &str,
) -> i32 {
    let base = client.base_url().to_string();
    let mut agent = with.unwrap_or_else(|| "rokha".into());
    let t = Theme::detect();
    let sess = match crate::gate::require_lab(&base, feature).await {
        Ok(s) => s,
        Err(code) => return code,
    };
    theme::banner(&format!("talking with {}", display_name(&agent)));
    let http = crate::api_client::http_client();

    let mut browser = if use_browser {
        match crate::browser::Browser::launch_or_attach(&super::lab::site(&base)).await {
            Ok(b) => {
                println!(
                    "  {}",
                    t.dim("browser control on: Rokha can steer the page")
                );
                Some(b)
            }
            Err(e) => {
                eprintln!("  {}", t.dim(&format!("browser control unavailable: {e}")));
                None
            }
        }
    } else {
        None
    };

    println!("{}", super::home::account_card(&t, &sess));
    println!();

    // One Rokha, every window: open the conversation the person's other
    // windows share (best effort; a failure starts a new one on the first turn).
    let mut chat = Thread::default();
    match super::session::open(&http, &base, &sess, &conv).await {
        Ok(Some(id)) => {
            chat.known = recap(&http, &base, &sess, &id, conv != Conversation::New, &t).await;
            chat.id = Some(id);
        }
        Ok(None) => {}
        Err(e) => eprintln!(
            "  {}",
            t.dim(&format!(
                "could not open the conversation ({e}); starting a new one"
            ))
        ),
    }

    println!(
        "  {}",
        t.faint("Talk, or type /help. /with @handle talks to another agent · /exit leaves")
    );
    println!();

    // Turns from the person's other windows (phone, Lab, outside agents).
    let mut live = crate::live::spawn(&base, sess.jwt());
    let mut live_on = true;
    let mut my_device: Option<String> = None;

    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    loop {
        let who = if is_rokha(&agent) {
            String::new()
        } else {
            t.dim(&format!("{} ", display_name(&agent)))
        };
        print!("{who}{}", t.prompt());
        let _ = std::io::stdout().flush();

        let line = loop {
            tokio::select! {
                l = lines.next_line() => break l,
                evt = live.recv(), if live_on => match evt {
                    Some(evt) => {
                        if on_live(evt, &mut chat, &mut my_device, &http, &base, &sess, &t).await {
                            print!("{who}{}", t.prompt());
                            let _ = std::io::stdout().flush();
                        }
                    }
                    None => live_on = false,
                },
            }
        };
        let line = match line {
            Ok(Some(l)) => l,
            Ok(None) => break,
            Err(e) => {
                eprintln!("input error: {e}");
                break;
            }
        };
        let msg = line.trim();
        if msg.is_empty() {
            continue;
        }
        if let Some(cmd) = msg.strip_prefix('/') {
            match slash(cmd, &base, &sess, &http, &mut agent, &mut chat, &t).await {
                Flow::Exit => break,
                Flow::Next => continue,
            }
        }
        let rokha = is_rokha(&agent);
        if rokha && chat.id.is_none() {
            chat.id = super::session::create(&http, &base, &sess).await.ok();
            chat.known = 0;
        }
        let sid = if rokha { chat.id.clone() } else { None };
        let turn = run_turn(
            &http,
            &base,
            sess.jwt(),
            &agent,
            msg,
            sid.as_deref(),
            browser.as_mut(),
            t,
        )
        .await;
        if let (Some(reply), Some(id)) = (turn, sid) {
            if super::session::append(&http, &base, &sess, &id, msg, &reply, None)
                .await
                .is_ok()
            {
                chat.known += 2;
            }
        }
    }
    drop(live);
    println!("{}", t.dim("seeds away."));
    0
}

/// The conversation the chat has open, and how many of its saved messages
/// are already on screen.
#[derive(Default)]
struct Thread {
    id: Option<String>,
    known: usize,
}

/// Print the last few messages of a resumed conversation. Returns how many
/// messages it holds.
async fn recap(
    http: &reqwest::Client,
    base: &str,
    sess: &Session,
    id: &str,
    show: bool,
    t: &Theme,
) -> usize {
    let msgs = match super::session::messages(http, base, sess, id).await {
        Ok(m) => m,
        Err(_) => return 0,
    };
    if show && !msgs.is_empty() {
        println!(
            "  {}",
            t.faint(&format!(
                "carrying on your conversation ({} messages) · ro chat --new starts another",
                msgs.len()
            ))
        );
        for m in msgs.iter().skip(msgs.len().saturating_sub(4)) {
            let text = crate::live::clean(&m.text, 240, false);
            let who = if m.from_person { "you" } else { "Rokha" };
            println!("  {} {}", t.faint(&format!("{who:>5}")), t.dim(&text));
        }
        println!();
    }
    msgs.len()
}

/// Handle one live event. Returns true when it printed (so the prompt is
/// drawn again).
async fn on_live(
    evt: LiveEvent,
    chat: &mut Thread,
    my_device: &mut Option<String>,
    http: &reqwest::Client,
    base: &str,
    sess: &Session,
    t: &Theme,
) -> bool {
    match evt {
        LiveEvent::Hello { device_id } => {
            *my_device = device_id;
            false
        }
        LiveEvent::BoardChanged => false,
        LiveEvent::ChatTurn {
            session_id,
            origin,
            client,
            origin_device_id,
        } => {
            if crate::live::is_own_turn(&origin, origin_device_id.as_deref(), my_device.as_deref())
            {
                return false;
            }
            let from = crate::live::origin_label(&origin, client.as_deref());
            let open = chat.id.is_some() && session_id == chat.id;
            if !open {
                let hint = match &session_id {
                    Some(id) => {
                        format!(" · ro chat --session {}", crate::live::clean(id, 64, false))
                    }
                    None => String::new(),
                };
                println!();
                println!(
                    "  {}",
                    t.faint(&format!(
                        "· {from} spoke with Rokha in another conversation{hint}"
                    ))
                );
                return true;
            }
            let id = chat.id.clone().unwrap_or_default();
            let msgs = match super::session::messages(http, base, sess, &id).await {
                Ok(m) => m,
                Err(_) => return false,
            };
            // The turn is announced when it finishes and again once saved;
            // only the saved messages past what is on screen print.
            if msgs.len() <= chat.known {
                chat.known = msgs.len();
                return false;
            }
            println!();
            println!("  {}", t.faint(&format!("↳ from {from}")));
            for m in &msgs[chat.known..] {
                let text = crate::live::clean(&m.text, 4000, true);
                let who = if m.from_person { "you" } else { "Rokha" };
                for (i, l) in text.lines().enumerate() {
                    let tag = if i == 0 { who } else { "" };
                    println!("  {} {}", t.faint(&format!("{tag:>5}")), t.dim(l));
                }
            }
            chat.known = msgs.len();
            true
        }
        LiveEvent::DevicePaired { label, .. } => {
            let label = label
                .map(|l| crate::live::clean(&l, 40, false))
                .unwrap_or_else(|| "a phone".into());
            println!();
            println!(
                "  {}",
                t.faint(&format!(
                    "· {label} was paired with your account · ro devices"
                ))
            );
            true
        }
        LiveEvent::DeviceRevoked { .. } => {
            println!();
            println!("  {}", t.faint("· a phone was unpaired · ro devices"));
            true
        }
    }
}

enum Flow {
    Next,
    Exit,
}

async fn slash(
    cmd: &str,
    base: &str,
    sess: &Session,
    http: &reqwest::Client,
    agent: &mut String,
    chat: &mut Thread,
    t: &Theme,
) -> Flow {
    let mut parts = cmd.splitn(2, ' ');
    let head = parts.next().unwrap_or("");
    let rest = parts.next().unwrap_or("").trim().to_string();
    let words: Vec<String> = rest.split_whitespace().map(str::to_string).collect();
    match head {
        "exit" | "quit" | "q" => return Flow::Exit,
        "help" | "?" => print_help(t),
        "with" | "to" => {
            if rest.is_empty() {
                println!(
                    "  {}",
                    t.dim("talking with ") + &t.ice_bold(&display_name(agent))
                );
            } else {
                *agent = rest.trim_start_matches('@').to_string();
                println!(
                    "  {} now talking with {}",
                    t.check(),
                    t.ice_bold(&display_name(agent))
                );
            }
        }
        "rokha" => {
            *agent = "rokha".into();
            println!("  {} back with {}", t.check(), t.ice_bold("Rokha"));
        }
        "new" | "clear" | "reset" => {
            match super::session::clear_live(http, base, sess).await {
                Ok(n) => println!(
                    "  {} fresh start ({n} messages cleared from her live memory)",
                    t.check()
                ),
                Err(e) => println!("  {} {e}", t.warn()),
            }
            chat.id = None;
            chat.known = 0;
        }
        "session" => match &chat.id {
            Some(id) => println!("  {} {}", t.dim("conversation"), t.faint(id)),
            None => println!(
                "  {}",
                t.dim("no conversation yet: the next turn starts one")
            ),
        },
        "agents" => {
            super::agents::list(base, true).await;
        }
        "plan" => {
            super::home::plan(base).await;
        }
        "desk" | "lab" => {
            super::lab::digest(base).await;
        }
        "cards" | "board" => {
            super::lab::board(
                base,
                None,
                None,
                None,
                if rest.is_empty() { None } else { Some(rest) },
            )
            .await;
        }
        "tools" => {
            super::tools::catalog(base, if rest.is_empty() { None } else { Some(rest) }, None)
                .await;
        }
        "call" => {
            if let Some((tool, args)) = words.split_first() {
                super::tools::call(base, tool, args, None).await;
            } else {
                println!("  {}", t.dim("/call <tool> key=value …"));
            }
        }
        "hunt" => {
            super::work::hunt(base, words).await;
        }
        "market" => {
            super::work::market(base, words, None, false, 12).await;
        }
        "rig" => {
            if let Some((id, input)) = words.split_first() {
                super::work::rig_run(base, id, input.to_vec(), false).await;
            } else {
                println!("  {}", t.dim("/rig <id> input…"));
            }
        }
        "open" => {
            super::home::open(base, if rest.is_empty() { "desk" } else { &rest });
        }
        other => println!("  {} unknown command /{other} · /help", t.warn()),
    }
    Flow::Next
}

/// Stream one turn and render it live. Returns the reply text when the turn
/// produced one.
#[allow(clippy::too_many_arguments)]
pub async fn run_turn(
    http: &reqwest::Client,
    base: &str,
    jwt: &str,
    agent: &str,
    message: &str,
    session_id: Option<&str>,
    browser: Option<&mut crate::browser::Browser>,
    t: Theme,
) -> Option<String> {
    if !is_rokha(agent) {
        return one_shot_turn(http, base, jwt, agent, message, t).await;
    }
    let final_json: RefCell<serde_json::Value> = RefCell::new(serde_json::Value::Null);
    let header_shown = Cell::new(false);
    let reply = RefCell::new(String::new());
    let directives: RefCell<Option<serde_json::Value>> = RefCell::new(None);
    let thinking: RefCell<Option<theme::Spinner>> =
        RefCell::new(Some(theme::Spinner::start("thinking")));
    let stop_spin = || {
        if let Some(s) = thinking.borrow_mut().take() {
            s.stop();
        }
    };
    let mark = if is_rokha(agent) {
        t.seed()
    } else {
        t.ice_bold(&format!(
            "{} {}",
            if t.unicode { "◆" } else { "*" },
            display_name(agent)
        ))
    };

    let render = |evt: ChatEvent| match evt {
        ChatEvent::ContentStart => {}
        ChatEvent::ContentDelta { text } => {
            stop_spin();
            if !header_shown.get() {
                print!("{mark}  ");
                header_shown.set(true);
            }
            print!("{}", t.text(&text));
            let _ = std::io::stdout().flush();
            reply.borrow_mut().push_str(&text);
        }
        ChatEvent::ToolStart { tool } => {
            stop_spin();
            if header_shown.get() {
                println!();
            }
            println!("   {}", t.dim(&format!("{} {tool}…", t.arrow())));
            header_shown.set(false);
            *thinking.borrow_mut() = Some(theme::Spinner::start(&format!("working: {tool}")));
        }
        ChatEvent::ToolResult { tool, error } => {
            stop_spin();
            if let Some(err) = error {
                println!(
                    "   {}",
                    t.dim(&format!("↳ {tool} failed: {}", theme::trunc(&err, 100)))
                );
            }
        }
        ChatEvent::Content { json } => {
            stop_spin();
            if reply.borrow().is_empty() {
                let text = stream::content_text(&json);
                if !text.is_empty() {
                    print!("{mark}  {}", t.text(&text));
                    reply.borrow_mut().push_str(&text);
                }
            }
            if let Some(d) = stream::ui_directives(&json) {
                *directives.borrow_mut() = Some(d);
            }
            *final_json.borrow_mut() = json;
        }
        ChatEvent::Error { message, status } => {
            stop_spin();
            println!();
            eprintln!("{} {message}", t.warn());
            maybe_upsell(status, &message, t);
        }
        ChatEvent::Done => stop_spin(),
    };

    let res = stream::stream_chat(http, base, Some(jwt), agent, message, session_id, render).await;
    stop_spin();
    println!();
    print_traces(base, &final_json.into_inner(), &reply.borrow(), t);
    println!();

    if let (Some(b), Some(dirs)) = (browser, directives.into_inner()) {
        if let Err(e) = b.apply_directives(&dirs).await {
            eprintln!("  {}", t.dim(&format!("browser steer failed: {e}")));
        }
    }
    if let Err(e) = res {
        eprintln!("{} {e}", t.warn());
        let status = if e.contains("HTTP 402") {
            402
        } else if e.contains("HTTP 429") {
            429
        } else if e.contains("HTTP 404") {
            eprintln!(
                "  {}",
                t.dim("No agent by that handle. /agents lists them.")
            );
            0
        } else {
            0
        };
        maybe_upsell(status, &e, t);
        return None;
    }
    let r = reply.into_inner();
    if r.trim().is_empty() {
        None
    } else {
        Some(r)
    }
}

/// Another agent's turn, on its one-answer door. Only that door holds the
/// agent's own rig runs to their end for a caller with no page to watch them
/// (erebus stamps `one_shot` there, never on the stream door), so a terminal
/// talks to other agents through it.
async fn one_shot_turn(
    http: &reqwest::Client,
    base: &str,
    jwt: &str,
    agent: &str,
    message: &str,
    t: Theme,
) -> Option<String> {
    let handle: String = agent
        .trim_start_matches('@')
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    let spin = theme::Spinner::start(&format!("@{handle} is working"));
    let resp = http
        .post(format!(
            "{}/api/agents/{handle}/chat",
            base.trim_end_matches('/')
        ))
        .bearer_auth(jwt)
        .json(&serde_json::json!({ "message": message }))
        .send()
        .await;
    spin.stop();
    let mark = t.ice_bold(&format!("{} @{handle}", if t.unicode { "◆" } else { "*" }));
    match resp {
        Ok(r) => {
            let status = r.status().as_u16();
            let v: serde_json::Value = r.json().await.unwrap_or_default();
            if !(200..300).contains(&status) {
                let msg = crate::render::s(&v, &["message", "error"]);
                eprintln!("{} HTTP {status}: {msg}", t.warn());
                if status == 404 {
                    eprintln!(
                        "  {}",
                        t.dim("No agent by that handle. `ro agents` lists them.")
                    );
                }
                maybe_upsell(status as u64, &msg, t);
                return None;
            }
            let text = stream::content_text(&v);
            for tc in crate::render::arr(&v, &["metadata.tool_calls", "tool_calls"]) {
                let name = crate::render::s(tc, &["function.name", "name"]);
                if !name.is_empty() {
                    println!("   {}", t.dim(&format!("{} {name}", t.arrow())));
                }
            }
            println!("{mark}  {}", t.text(&text));
            print_traces(base, &v, &text, t);
            println!();
            if text.trim().is_empty() {
                None
            } else {
                Some(text)
            }
        }
        Err(e) => {
            eprintln!("{} {e}", t.warn());
            None
        }
    }
}

/// Every run a turn started, as a link to its page.
fn print_traces(base: &str, payload: &serde_json::Value, reply: &str, t: Theme) {
    for id in stream::trace_ids(payload, reply) {
        println!(
            "   {} {}",
            t.dim("↳ trace"),
            t.ice(&stream::run_link(base, &id))
        );
    }
}

fn maybe_upsell(status: u64, message: &str, t: Theme) {
    let m = message.to_lowercase();
    let limit = status == 402
        || status == 429
        || ["limit", "quota", "budget", "allowance", "upgrade", "spent"]
            .iter()
            .any(|w| m.contains(w));
    if limit {
        eprintln!(
            "  {}",
            t.amber("That is an allowance limit. It resets at 00:00 UTC.")
        );
        eprintln!(
            "  {}",
            t.dim("ro plan shows what is left · model steps run on your own model key")
        );
    }
}

fn print_help(t: &Theme) {
    let rows = [
        (
            "/with @handle",
            "talk to another agent (/rokha to come back)",
        ),
        ("/new", "fresh start: clear her live memory"),
        ("/session", "the conversation this chat is in"),
        ("/agents", "agents you can talk to"),
        ("/desk · /cards", "your Desk at a glance · its cards"),
        ("/market <q>", "search the Market"),
        ("/rig <id> <input>", "run a rig for real"),
        ("/hunt <lead>", "a deep dive on a link, repo or coin"),
        ("/tools <word>", "find a tool"),
        ("/call <tool> k=v", "call any tool"),
        ("/plan", "your plan and what is left today"),
        ("/open [desk|market]", "open it in the browser"),
        ("/exit", "leave"),
    ];
    println!();
    for (c, d) in rows {
        println!("  {}  {}", t.ice_bold(&format!("{c:<20}")), t.dim(d));
    }
    println!();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rokha_has_many_names() {
        for n in ["", "rokha", "@rokha_agent", "rokha-agent"] {
            assert!(is_rokha(n), "{n}");
        }
        assert!(!is_rokha("sid"));
        assert_eq!(display_name("@sid"), "@sid");
    }
}
