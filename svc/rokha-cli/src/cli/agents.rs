//! One-shot talk and the agent roster.
//!
//! - `ro chat "…"`             one turn with Rokha, streamed
//! - `ro ask @handle "…"`      one turn with any agent on the server
//! - `ro agents`               the agents you own, then everyone you can talk to

use super::common;
use crate::render::{self, arr, s};
use crate::theme::{self, Theme};
use serde_json::{json, Value};

/// `ro chat` / `ro ask`
pub async fn chat(base: &str, agent: &str, message: &str) -> i32 {
    let feature = if super::agent::is_rokha(agent) {
        "ro chat"
    } else {
        "ro ask"
    };
    let sess = match crate::gate::require_lab(base, feature).await {
        Ok(s) => s,
        Err(c) => return c,
    };
    let http = crate::api_client::http_client();
    if render::json_mode() {
        // One answer as JSON: the agent's canonical turn.
        let path = if super::agent::is_rokha(agent) {
            "/api/agents/rokha-agent/chat".to_string()
        } else {
            format!("/api/agents/{}/chat", agent.trim_start_matches('@'))
        };
        let resp = http
            .post(format!("{}{path}", base.trim_end_matches('/')))
            .bearer_auth(sess.jwt())
            .json(&json!({ "message": message }))
            .send()
            .await;
        return match resp {
            Ok(r) => {
                let ok = r.status().is_success();
                let v: Value = r.json().await.unwrap_or(Value::Null);
                render::print_raw(&v);
                if ok {
                    0
                } else {
                    1
                }
            }
            Err(e) => {
                eprintln!("{feature}: {e}");
                1
            }
        };
    }
    let t = Theme::detect();
    match super::agent::run_turn(&http, base, sess.jwt(), agent, message, None, t).await {
        Some(_) => 0,
        None => 1,
    }
}

/// `ro agents [--all]`
pub async fn list(base: &str, everyone: bool) -> i32 {
    let lab = match common::lab(base, "ro agents").await {
        Ok(l) => l,
        Err(c) => return c,
    };
    let spin = theme::Spinner::start("reading the agents");
    let (mine, dir) = tokio::join!(
        lab.mcp.call("agents_mine", json!({})),
        lab.mcp.call("agents_directory", json!({})),
    );
    spin.stop();
    let mine = mine.map(|o| o.value).unwrap_or(Value::Null);
    let dir = dir.map(|o| o.value).unwrap_or(Value::Null);
    if render::json_mode() {
        render::print_raw(&json!({ "mine": mine, "directory": dir }));
        return 0;
    }
    let t = Theme::detect();
    let own = arr(&mine, &["agents"]);
    println!();
    println!("{}", t.rule(&format!("Yours · {}", own.len())));
    if own.is_empty() {
        println!("  {}", t.dim("None yet. Build one with Rokha (ro agent) or: ro call agent_create name=… handle=…"));
    } else {
        let rows: Vec<Vec<String>> = own
            .iter()
            .map(|a| {
                let live = s(a, &["status"]) == "live";
                vec![
                    t.ice_bold(&format!("@{}", s(a, &["handle"]))),
                    if live {
                        t.ok("live")
                    } else {
                        t.faint(&s(a, &["status"]))
                    },
                    t.dim(&s(a, &["mode"])),
                    t.text(&s(a, &["name"])),
                ]
            })
            .collect();
        print!(
            "{}",
            render::table(&t, &["handle", "status", "mode", "name"], &rows)
        );
    }
    let all = arr(&dir, &["agents"]);
    let shown: Vec<&Value> = if everyone {
        all.iter().collect()
    } else {
        all.iter().take(8).collect()
    };
    println!();
    println!("{}", t.rule(&format!("On Rokha · {}", all.len())));
    let rows: Vec<Vec<String>> = shown
        .iter()
        .map(|a| {
            let house = a.get("in_house").and_then(|h| h.as_bool()).unwrap_or(false);
            vec![
                t.ice_bold(&format!("@{}", s(a, &["handle"]))),
                if house {
                    t.dim("house")
                } else {
                    t.faint("builder")
                },
                format!(
                    "{} {}",
                    t.text(&s(a, &["name"])),
                    t.dim(&s(a, &["role", "about"]))
                ),
            ]
        })
        .collect();
    print!("{}", render::table(&t, &["handle", "", "who"], &rows));
    println!();
    if !everyone && all.len() > shown.len() {
        println!(
            "  {}",
            t.faint(&format!(
                "+{} more · ro agents --all",
                all.len() - shown.len()
            ))
        );
    }
    println!(
        "  {}",
        t.faint("talk to one: ro ask @handle \"…\" · or ro agent --with @handle")
    );
    println!();
    0
}
