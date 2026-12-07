//! `ro start`: the first loop from a terminal. Sign in if needed, pick a
//! desk, say the first thing you want done, and one agent works the card.
//! Free: no Lab, no card and no wallet needed. If an AGENTS.md sits in the
//! folder you run it from, it offers to bring it as the desk's playbook notes.

use crate::credentials;
use crate::theme::Theme;
use serde_json::{json, Value};
use std::io::Write;
use std::time::Duration;

const POLL_EVERY: Duration = Duration::from_secs(5);
const POLL_FOR: Duration = Duration::from_secs(8 * 60);
const CONTEXT_MAX: usize = 4000;

fn ask(prompt: &str) -> String {
    print!("{prompt}");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    line.trim().to_string()
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// The last note on a card that the person did not write.
fn result_of(item: &Value) -> Option<String> {
    item.get("replies")
        .and_then(Value::as_array)?
        .iter()
        .rev()
        .find(|r| text(r, "by") != "person")
        .map(|r| text(r, "text").to_string())
        .filter(|t| !t.is_empty())
}

pub async fn start(
    base: &str,
    desk: Option<String>,
    first: Option<String>,
    no_context: bool,
) -> i32 {
    let t = Theme::detect();
    let http = crate::api_client::http_client();
    println!("{}", t.ice("Rokha: Put your agents to work."));
    println!(
        "{}",
        t.dim("Start with one agent and a skill loop. Free: no card, no wallet.")
    );

    if credentials::load().is_none() {
        println!("\nFirst, sign in (Google or a wallet, in your browser).");
        let code = super::auth::login(base, false).await;
        if code != 0 {
            return code;
        }
    }
    let Some(creds) = credentials::load() else {
        eprintln!("{} ro start: not signed in. Run ro login.", t.warn());
        return 1;
    };

    let desks: Value = match http.get(format!("{base}/api/lab/start")).send().await {
        Ok(r) if r.status().is_success() => r.json().await.unwrap_or(Value::Null),
        _ => {
            eprintln!(
                "{} ro start: could not read the desks from {base}",
                t.warn()
            );
            return 1;
        }
    };
    let list: Vec<Value> = desks["desks"].as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        eprintln!("{} ro start: the server listed no desks", t.warn());
        return 1;
    }

    let picked = match desk {
        Some(k) => list
            .iter()
            .find(|d| text(d, "key").eq_ignore_ascii_case(k.trim()))
            .cloned(),
        None => {
            println!("\nPick a desk:");
            for (i, d) in list.iter().enumerate() {
                println!(
                    "  {}. {}  {}",
                    i + 1,
                    text(d, "name"),
                    t.dim(text(d, "line"))
                );
            }
            let a = ask("Desk [1]: ");
            let n = if a.is_empty() {
                1
            } else {
                a.parse::<usize>().unwrap_or(0)
            };
            list.get(n.wrapping_sub(1)).cloned()
        }
    };
    let Some(picked) = picked else {
        let keys: Vec<&str> = list.iter().map(|d| text(d, "key")).collect();
        eprintln!("{} ro start: pick one of {}", t.warn(), keys.join(", "));
        return 2;
    };

    let answer = match first {
        Some(a) => a,
        None => {
            println!("\n{}", text(&picked, "question"));
            println!(
                "{}",
                t.dim(&format!("For example: {}", text(&picked, "example")))
            );
            ask("> ")
        }
    };
    if answer.trim().chars().count() < 4 {
        eprintln!(
            "{} ro start: say the one thing you want done, in a sentence",
            t.warn()
        );
        return 2;
    }

    let mut body = json!({ "desk": text(&picked, "key"), "first_card": answer.trim() });
    if !no_context {
        if let Ok(md) = std::fs::read_to_string("AGENTS.md") {
            if !md.trim().is_empty() {
                let a =
                    ask("\nFound AGENTS.md here. Bring it as this desk's playbook notes? [Y/n]: ");
                if a.is_empty() || a.eq_ignore_ascii_case("y") || a.eq_ignore_ascii_case("yes") {
                    let cut: String = md.chars().take(CONTEXT_MAX).collect();
                    if md.chars().count() > CONTEXT_MAX {
                        println!(
                            "{}",
                            t.dim("It is longer than 4000 characters; the first 4000 are kept.")
                        );
                    }
                    body["agents_md"] = json!(cut);
                }
            }
        }
    }

    let res = http
        .post(format!("{base}/api/lab/start"))
        .bearer_auth(&creds.jwt)
        .json(&body)
        .send()
        .await;
    let (status, made): (u16, Value) = match res {
        Ok(r) => (r.status().as_u16(), r.json().await.unwrap_or(Value::Null)),
        Err(e) => {
            eprintln!("{} ro start: could not reach {base} ({e})", t.warn());
            return 1;
        }
    };
    if status != 200 || made["ok"] != true {
        let msg = text(&made, "message");
        eprintln!(
            "{} ro start: {}",
            t.warn(),
            if msg.is_empty() {
                "the desk could not be started"
            } else {
                msg
            }
        );
        if status == 401 {
            eprintln!(
                "  {}",
                t.dim("Your sign-in has expired: run ro login, then ro start again.")
            );
        }
        if status == 402 {
            eprintln!(
                "  {}",
                t.dim(&format!("Plans: {}", crate::gate::PRICING_URL))
            );
        }
        return 1;
    }
    let card = text(&made, "card").to_string();
    let lab = format!("{base}{}", text(&made, "lab"));
    if let Some(says) = made.pointer("/context/says").and_then(Value::as_str) {
        println!("{}", t.dim(says));
    }
    match text(&made, "model_key") {
        "taste_spent" | "none" => {
            println!(
                "\nYour card is on the desk, but today's free model allowance is used.\nAdd your own model key in Keys, or upgrade to the Lab ({}), and your agent picks it up.",
                crate::gate::PRICING_URL
            );
            println!("Desk: {lab}");
            return 0;
        }
        _ => {}
    }
    println!(
        "\n{} Your agent is working the card. This usually takes a minute or two.",
        t.ok("✓")
    );

    let started = std::time::Instant::now();
    let mut last: Option<Value> = None;
    while started.elapsed() < POLL_FOR {
        tokio::time::sleep(POLL_EVERY).await;
        let Ok(r) = http
            .get(format!("{base}/api/lab/items/{card}"))
            .bearer_auth(&creds.jwt)
            .send()
            .await
        else {
            continue;
        };
        let Ok(j) = r.json::<Value>().await else {
            continue;
        };
        let item = j["item"].clone();
        let column = text(&item, "column").to_string();
        last = Some(item);
        if column == "needs_you" || column == "done" {
            break;
        }
    }
    let Some(item) = last else {
        println!("No answer yet. Your desk: {lab}");
        return 0;
    };
    match result_of(&item) {
        Some(r) => println!("\n{}\n{r}\n", t.ice(text(&item, "title"))),
        None => {
            println!("Still working. Your desk: {lab}");
            return 0;
        }
    }
    if text(&item, "column") == "needs_you" {
        let a = ask("Approve it? [Y/n]: ");
        if a.is_empty() || a.eq_ignore_ascii_case("y") || a.eq_ignore_ascii_case("yes") {
            let ok = http
                .post(format!("{base}/api/lab/items/{card}/move"))
                .bearer_auth(&creds.jwt)
                .json(&json!({ "column": "done", "reason": "Approved from ro start" }))
                .send()
                .await
                .map(|r| r.status().is_success())
                .unwrap_or(false);
            if ok {
                println!("{} Approved. Your first loop is done.", t.ok("✓"));
            } else {
                println!("Approve it on your desk: {lab}");
            }
        }
    }
    println!("Your desk: {lab}");
    println!(
        "{}",
        t.dim("Next: make it recurring, or connect another agent (https://rokha.ai/developers).")
    );
    0
}
