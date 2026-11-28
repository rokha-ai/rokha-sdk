//! Finding and running things: the Market, your rigs, a rig run held to its
//! end, traces (the receipts) and Hunt.

use super::common;
use crate::render::{self, arr, s, when};
use crate::theme::{self, Theme};
use serde_json::{json, Map, Value};

/// `ro market [query]`
pub async fn market(
    base: &str,
    query: Vec<String>,
    kind: Option<String>,
    proven: bool,
    limit: u32,
) -> i32 {
    let lab = match common::lab(base, "ro market").await {
        Ok(l) => l,
        Err(c) => return c,
    };
    let mut a = Map::new();
    let q = query.join(" ");
    if !q.is_empty() {
        a.insert("q".into(), json!(q));
    }
    if let Some(k) = kind {
        a.insert("aisle".into(), json!(k));
    }
    if proven {
        a.insert("proven".into(), json!(true));
    }
    a.insert("limit".into(), json!(limit));
    let v = match lab
        .call("market_search", Value::Object(a), "searching the Market")
        .await
    {
        Ok(v) => v,
        Err(c) => return c,
    };
    common::show(&v, |t, v| {
        let items = arr(v, &["market.items", "items"]);
        println!();
        if items.is_empty() {
            println!("  {}", t.dim(&format!("Nothing in the Market for '{q}'.")));
            println!();
            return;
        }
        let rows: Vec<Vec<String>> = items
            .iter()
            .map(|i| {
                let proven = i.get("proven").and_then(|p| p.as_bool()).unwrap_or(false);
                let price = match i.get("price") {
                    Some(p) if !p.is_null() => {
                        let usd = p.get("usd").and_then(|u| u.as_f64()).unwrap_or(0.0);
                        let per = p.get("runs_per_pack").and_then(|r| r.as_i64());
                        match per {
                            Some(n) => format!("${usd:.2}/{n}"),
                            None => format!("${usd:.2}"),
                        }
                    }
                    _ => "free".into(),
                };
                vec![
                    t.ice_bold(&s(i, &["id"])),
                    t.dim(&s(i, &["kind"])),
                    if proven {
                        t.ok("proven")
                    } else {
                        t.faint("—")
                    },
                    t.amber(&price),
                    format!(
                        "{} {}",
                        t.text(&s(i, &["title"])),
                        t.dim(&s(i, &["tagline", "subtitle"]))
                    ),
                ]
            })
            .collect();
        print!(
            "{}",
            render::table(t, &["id", "kind", "", "price", "what"], &rows)
        );
        println!();
        let total = s(v, &["market.total", "total"]);
        let count = if total.is_empty() {
            format!("{}", items.len())
        } else {
            format!("{} of {total}", items.len())
        };
        println!(
            "  {}",
            t.faint(&format!("{count} · run one: ro rig <id> \"input\""))
        );
        println!();
    });
    0
}

/// `ro rigs [query]` — the rigs you own.
pub async fn rigs(base: &str, query: Option<String>) -> i32 {
    let lab = match common::lab(base, "ro rigs").await {
        Ok(l) => l,
        Err(c) => return c,
    };
    let mut a = json!({ "limit": 30 });
    if let Some(q) = query {
        a["query"] = json!(q);
    }
    let v = match lab.call("rig_search", a, "reading your rigs").await {
        Ok(v) => v,
        Err(c) => return c,
    };
    common::show(&v, |t, v| {
        let list = arr(v, &["data", "rigs"]);
        println!();
        if list.is_empty() {
            println!("  {}", t.dim("No rigs yet. Ask Rokha to build one: ro agent, or adopt one: ro rig <market id> \"input\""));
            println!();
            return;
        }
        let rows: Vec<Vec<String>> = list
            .iter()
            .map(|r| {
                let public = r
                    .get("is_public")
                    .and_then(|p| p.as_bool())
                    .unwrap_or(false);
                vec![
                    t.text(&s(r, &["content.name", "name", "key"])),
                    if public {
                        t.ok("public")
                    } else {
                        t.faint("private")
                    },
                    t.dim(&when(&s(r, &["updated_at", "created_at"]))),
                    t.faint(&s(r, &["id"])),
                ]
            })
            .collect();
        print!("{}", render::table(t, &["rig", "", "updated", "id"], &rows));
        println!();
        println!("  {}", t.faint("run one: ro rig <id> \"input\""));
        println!();
    });
    0
}

/// How the person named the rig → rig_run's arguments.
pub fn rig_target(id: &str) -> Value {
    if uuid::Uuid::parse_str(id).is_ok() {
        return json!({ "rig_id": id });
    }
    match id.split_once('/') {
        Some((p, e)) if !p.is_empty() && !e.is_empty() => {
            json!({ "provider_id": p, "external_id": e })
        }
        _ => json!({ "provider_id": "rokha", "external_id": id }),
    }
}

/// `ro rig <id> [input]` — run a rig for real, wait for it, show the output.
pub async fn rig_run(base: &str, id: &str, input: Vec<String>, no_wait: bool) -> i32 {
    let lab = match common::lab(base, "ro rig").await {
        Ok(l) => l,
        Err(c) => return c,
    };
    let mut a = rig_target(id);
    let input = input.join(" ");
    if !input.is_empty() {
        a["input"] = json!(input);
    }
    if !no_wait {
        a["wait"] = json!(true);
    }
    let t = Theme::detect();
    if !render::json_mode() {
        println!(
            "{} {} {}",
            t.ice(t.arrow()),
            t.ice_bold(id),
            t.dim(if input.is_empty() { "" } else { &input })
        );
        println!(
            "  {}",
            t.faint("runs for real on your account · the trace is the receipt")
        );
    }
    let v = match lab.call("rig_run", a, "running").await {
        Ok(v) => v,
        Err(c) => return c,
    };
    let run_id = s(&v, &["run_id"]);
    // A run that outlived the wait: hold it to its end through its trace.
    let mut v = v;
    let status = s(&v, &["status", "run.status"]);
    if !no_wait && !run_id.is_empty() && !is_final(&status) {
        let spin = theme::Spinner::start("still running");
        for _ in 0..90 {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            if let Ok(o) = lab.mcp.call("trace_get", json!({ "run_id": run_id })).await {
                let st = s(&o.value, &["status", "run.status"]);
                if is_final(&st) {
                    v = json!({ "run_id": run_id, "stage_url": s(&v, &["stage_url"]), "status": st, "run": o.value });
                    break;
                }
            }
        }
        spin.stop();
    }
    common::show(&v, print_run);
    let st = s(&v, &["status", "run.status"]);
    if st.is_empty() || st == "success" || st == "running" || st == "queued" || no_wait {
        0
    } else {
        1
    }
}

fn is_final(st: &str) -> bool {
    matches!(
        st,
        "success" | "error" | "failed" | "partial" | "needs_runtime" | "cancelled" | "timeout"
    )
}

fn print_run(t: &Theme, v: &Value) {
    println!();
    let st = s(v, &["status", "run.status"]);
    let badge = match st.as_str() {
        "success" => t.ok(&format!("{} success", if t.unicode { "✓" } else { "ok" })),
        "" | "running" | "queued" => t.ice("running"),
        other => t.amber(other),
    };
    println!("  {}  {}", badge, t.faint(&s(v, &["run_id"])));
    let out = v
        .get("output")
        .or_else(|| v.pointer("/run/output"))
        .or_else(|| v.get("result"))
        .cloned()
        .unwrap_or(Value::Null);
    match &out {
        Value::Null => {}
        Value::String(text) => {
            println!();
            let width = render::term_width().saturating_sub(4);
            let lines: Vec<&str> = text.lines().collect();
            for l in lines.iter().take(40) {
                println!("  {}", t.text(&theme::trunc(l, width)));
            }
            if lines.len() > 40 {
                println!(
                    "  {}",
                    t.faint(&format!("… {} more lines in the trace", lines.len() - 40))
                );
            }
        }
        other => {
            println!();
            println!("{}", render::json(t, other, 400));
        }
    }
    let err = s(v, &["error.message", "run.error.message", "error"]);
    if !err.is_empty() {
        println!("  {} {}", t.warn(), t.text(&err));
    }
    let stage = s(v, &["stage_url"]);
    println!();
    if !stage.is_empty() {
        println!("  {} {}", t.dim("dashboard"), t.ice(&stage));
    }
    let rid = s(v, &["run_id"]);
    if !rid.is_empty() {
        println!(
            "  {} {}",
            t.dim("receipt  "),
            t.faint(&format!("ro trace {rid}"))
        );
    }
    println!();
}

/// `ro traces`
pub async fn traces(base: &str, limit: u32, rig: Option<String>) -> i32 {
    let lab = match common::lab(base, "ro traces").await {
        Ok(l) => l,
        Err(c) => return c,
    };
    let mut a = json!({ "limit": limit });
    if let Some(r) = rig {
        a["rig_id"] = json!(r);
    }
    let v = match lab.call("trace_search", a, "reading your traces").await {
        Ok(v) => v,
        Err(c) => return c,
    };
    common::show(&v, |t, v| {
        let rows: Vec<Vec<String>> = arr(v, &["data"])
            .iter()
            .map(|x| {
                let st = s(x, &["status"]);
                vec![
                    t.dim(&when(&s(x, &["created_at"]))),
                    if st == "success" {
                        t.ok(&st)
                    } else {
                        t.amber(&st)
                    },
                    t.text(&s(x, &["summary", "node_id"])),
                    t.faint(&s(x, &["run_id", "id"])),
                ]
            })
            .collect();
        println!();
        if rows.is_empty() {
            println!(
                "  {}",
                t.dim("No traces yet. Every run leaves one: ro rig <id>")
            );
        } else {
            print!(
                "{}",
                render::table(t, &["when", "status", "what", "run"], &rows)
            );
            println!();
            println!(
                "  {}",
                t.faint(&format!(
                    "{} of {} · ro trace <run id>",
                    rows.len(),
                    s(v, &["total"])
                ))
            );
        }
        println!();
    });
    0
}

/// `ro trace <id>` — a run id first (the whole run), else one trace.
pub async fn trace(base: &str, id: &str) -> i32 {
    let lab = match common::lab(base, "ro trace").await {
        Ok(l) => l,
        Err(c) => return c,
    };
    let spin = theme::Spinner::start("reading the trace");
    let first = lab.mcp.call("trace_get", json!({ "run_id": id })).await;
    let got = match first {
        Ok(o) if !o.is_error && o.value.get("error").is_none() => Ok(o),
        _ => lab.mcp.call("trace_get", json!({ "id": id })).await,
    };
    spin.stop();
    match got {
        Ok(o) if !o.is_error => {
            common::show(&o.value, |t, v| {
                println!();
                let steps = arr(v, &["steps", "traces"]);
                if !steps.is_empty() {
                    println!("{}", t.rule(&format!("Run · {}", s(v, &["status"]))));
                    for st in steps {
                        let ok = s(st, &["status"]) == "success";
                        println!(
                            "  {} {}  {}",
                            if ok { t.check() } else { t.warn() },
                            t.text(&s(st, &["node_id", "label", "summary"])),
                            t.faint(&s(st, &["id", "trace_id"]))
                        );
                    }
                    println!();
                }
                common::show_json(t, v);
            });
            0
        }
        Ok(o) => {
            common::report_refusal("trace_get", &o);
            1
        }
        Err(e) => {
            eprintln!("ro trace: {e}");
            1
        }
    }
}

/// `ro hunt <lead>` — a deep dive on a link, handle, repo, package or coin.
pub async fn hunt(base: &str, target: Vec<String>) -> i32 {
    let target = target.join(" ");
    let lab = match common::lab(base, "ro hunt").await {
        Ok(l) => l,
        Err(c) => return c,
    };
    let v = match lab
        .call(
            "hunt_report",
            json!({ "target": target }),
            &format!("hunting {}", theme::trunc(&target, 40)),
        )
        .await
    {
        Ok(v) => v,
        Err(c) => return c,
    };
    common::show(&v, |t, v| {
        println!();
        println!(
            "{}",
            t.rule(&format!("Hunt · {}", theme::trunc(&target, 40)))
        );
        let headline = s(v, &["headline"]);
        if !headline.is_empty() {
            println!("  {}", t.frost(&headline));
        }
        let read = s(v, &["read", "verdict"]);
        if !read.is_empty() {
            println!();
            println!("  {} {}", t.ice_bold("read"), t.text(&read));
        }
        let report = s(v, &["report", "summary"]);
        let width = render::term_width().saturating_sub(4);
        if !report.is_empty() {
            println!();
        }
        for l in report.lines() {
            let l = l.trim_end();
            let heading = !l.is_empty()
                && l.chars()
                    .all(|c| c.is_ascii_uppercase() || " '’".contains(c));
            if l.is_empty() {
                println!();
            } else if heading {
                println!("  {}", t.ice_bold(l));
            } else {
                for w in super::tools::wrap(l, width) {
                    println!("  {}", t.text(&w));
                }
            }
        }
        let flags = arr(v, &["red_flags"]);
        println!();
        if flags.is_empty() {
            println!("  {} {}", t.check(), t.dim("no red flags found"));
        } else {
            println!("  {}", t.amber(&format!("red flags · {}", flags.len())));
            for f in flags {
                let line = f
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| s(f, &["label", "text", "title", "kind"]));
                let ev = s(f, &["evidence", "detail"]);
                println!(
                    "  {} {} {}",
                    t.amber("●"),
                    t.text(&line),
                    t.faint(&theme::trunc(&ev, 80))
                );
            }
        }
        let share = s(v, &["share_url"]);
        if !share.is_empty() {
            println!();
            println!("  {} {}", t.dim("share"), t.ice(&share));
        }
        if headline.is_empty() && report.is_empty() {
            println!();
            common::show_json(t, v);
        }
        println!();
    });
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rig_names_map_to_rig_run_arguments() {
        assert_eq!(
            rig_target("rokha/hunt"),
            json!({"provider_id": "rokha", "external_id": "hunt"})
        );
        assert_eq!(
            rig_target("hunt"),
            json!({"provider_id": "rokha", "external_id": "hunt"})
        );
        let id = "7cb2e4c7-6189-4fb8-80ff-0f1fae9ab99a";
        assert_eq!(rig_target(id), json!({"rig_id": id}));
    }
}
