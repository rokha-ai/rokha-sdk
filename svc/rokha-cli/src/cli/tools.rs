//! Every tool the account holds, and a way to call any of them.
//!
//! `ro tools` reads the platform's own catalog, so a tool shipped on the
//! server appears here at once with no CLI release; `ro call` runs any tool by
//! name. The registry search (`ro search`) stays for the open skill registry.

use super::common;
use crate::api_client::RokhaClient;
use crate::mcp::client::args_from_pairs;
use crate::render::{self, arr, s};
use crate::theme::{self, Theme};
use serde_json::{json, Value};

fn first_sentence(d: &str) -> String {
    let d = d.split_whitespace().collect::<Vec<_>>().join(" ");
    match d.find(". ") {
        Some(i) if i < 140 => d[..=i].to_string(),
        _ => d,
    }
}

/// `ro tools [filter] [--toolset x]`
pub async fn catalog(base: &str, filter: Option<String>, toolset: Option<String>) -> i32 {
    let lab = match common::lab(base, "ro tools").await {
        Ok(l) => l,
        Err(c) => return c,
    };
    let t = Theme::detect();
    // No filter, no toolset: the map of toolsets.
    if filter.is_none() && toolset.is_none() {
        let v = match lab
            .call("tools_catalog", json!({}), "reading the catalog")
            .await
        {
            Ok(v) => v,
            Err(c) => return c,
        };
        common::show(&v, |t, v| {
            println!();
            println!(
                "{}",
                t.rule(&format!("{} tools on your account", s(v, &["total"])))
            );
            for ts in arr(v, &["toolsets"]) {
                println!(
                    "  {}  {}  {}",
                    t.ice_bold(&format!("{:<7}", s(ts, &["name"]))),
                    t.amber(&format!("{:>3}", s(ts, &["tools"]))),
                    t.dim(&theme::trunc(
                        &s(ts, &["blurb"]),
                        render::term_width().saturating_sub(20)
                    ))
                );
            }
            println!();
            println!("  {}", t.faint("ro tools --toolset lab · ro tools <word> · ro tool <name> · ro call <name> key=value"));
            println!();
        });
        return 0;
    }
    let ts = toolset.as_deref().unwrap_or("all");
    let spin = theme::Spinner::start("listing tools");
    let got = lab.mcp.list(Some(ts)).await;
    spin.stop();
    let tools = match got {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{} {e}", t.warn());
            return 1;
        }
    };
    let f = filter.unwrap_or_default().to_lowercase();
    let hits: Vec<&Value> = tools
        .iter()
        .filter(|x| {
            f.is_empty()
                || s(x, &["name"]).to_lowercase().contains(&f)
                || s(x, &["description"]).to_lowercase().contains(&f)
        })
        .collect();
    if render::json_mode() {
        render::print_raw(&json!(hits));
        return 0;
    }
    let rows: Vec<Vec<String>> = hits
        .iter()
        .map(|x| {
            vec![
                t.ice_bold(&s(x, &["name"])),
                t.dim(&first_sentence(&s(x, &["description"]))),
            ]
        })
        .collect();
    println!();
    print!("{}", render::table(&t, &["tool", "what it does"], &rows));
    println!();
    println!(
        "  {}",
        t.faint(&format!(
            "{} tools · ro tool <name> for its inputs",
            rows.len()
        ))
    );
    println!();
    0
}

/// `ro tool <name>` — what one tool does and what it takes.
pub async fn describe(base: &str, name: &str) -> i32 {
    let lab = match common::lab(base, "ro tool").await {
        Ok(l) => l,
        Err(c) => return c,
    };
    let spin = theme::Spinner::start("reading the tool");
    let got = lab.mcp.list(Some("all")).await;
    spin.stop();
    let tools = match got {
        Ok(t) => t,
        Err(e) => {
            eprintln!("ro tool: {e}");
            return 1;
        }
    };
    let Some(tool) = tools.iter().find(|x| s(x, &["name"]) == name) else {
        let close: Vec<String> = tools
            .iter()
            .map(|x| s(x, &["name"]))
            .filter(|n| n.contains(name))
            .take(8)
            .collect();
        eprintln!(
            "No tool named '{name}'.{}",
            if close.is_empty() {
                String::new()
            } else {
                format!(" Close: {}", close.join(", "))
            }
        );
        return 1;
    };
    common::show(tool, |t, x| {
        println!();
        println!("  {}", t.frost(&s(x, &["name"])));
        println!();
        let desc = s(x, &["description"])
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        for line in wrap(&desc, render::term_width().saturating_sub(6)) {
            println!("  {}", t.text(&line));
        }
        let schema = x.get("inputSchema").cloned().unwrap_or(Value::Null);
        let req: Vec<String> = arr(&schema, &["required"])
            .iter()
            .filter_map(|r| r.as_str().map(str::to_string))
            .collect();
        if let Some(props) = schema.get("properties").and_then(|p| p.as_object()) {
            println!();
            let rows: Vec<Vec<String>> = props
                .iter()
                .map(|(k, p)| {
                    let ty = p
                        .get("enum")
                        .and_then(|e| e.as_array())
                        .map(|e| {
                            e.iter()
                                .filter_map(|v| v.as_str())
                                .collect::<Vec<_>>()
                                .join("|")
                        })
                        .unwrap_or_else(|| s(p, &["type"]));
                    vec![
                        if req.contains(k) {
                            t.ice_bold(k)
                        } else {
                            t.ice(k)
                        },
                        t.dim(&theme::trunc(&ty, 30)),
                        if req.contains(k) {
                            t.amber("required")
                        } else {
                            String::new()
                        },
                        t.text(&first_sentence(&s(p, &["description"]))),
                    ]
                })
                .collect();
            print!(
                "{}",
                render::table(t, &["input", "type", "", "about"], &rows)
            );
        }
        println!();
        let example: Vec<String> = req.iter().map(|r| format!("{r}=…")).collect();
        println!(
            "  {}",
            t.faint(&format!(
                "ro call {} {}",
                s(x, &["name"]),
                example.join(" ")
            ))
        );
        println!();
    });
    0
}

pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for w in text.split(' ') {
        if !line.is_empty() && line.chars().count() + w.chars().count() + 1 > width {
            out.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(w);
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

/// `ro call <tool> [key=value …] [--args '{json}']`
pub async fn call(base: &str, tool: &str, pairs: &[String], json_args: Option<String>) -> i32 {
    let mut args = match json_args {
        Some(j) => match serde_json::from_str::<Value>(&j) {
            Ok(v @ Value::Object(_)) => v,
            _ => {
                eprintln!("--args must be a JSON object");
                return 1;
            }
        },
        None => json!({}),
    };
    match args_from_pairs(pairs) {
        Ok(Value::Object(m)) => {
            for (k, v) in m {
                args[k] = v;
            }
        }
        Ok(_) => {}
        Err(e) => {
            eprintln!("ro call: {e}");
            return 1;
        }
    }
    let lab = match common::lab(base, "ro call").await {
        Ok(l) => l,
        Err(c) => return c,
    };
    match lab.call(tool, args, &format!("calling {tool}")).await {
        Ok(v) => {
            common::show(&v, |t, v| match v {
                Value::String(text) => println!("{}", t.text(text)),
                other => common::show_json(t, other),
            });
            0
        }
        Err(c) => c,
    }
}

/// `ro search <query>` — the open skill registry.
pub async fn search(client: &RokhaClient, query: &str) -> i32 {
    if let Err(c) = crate::gate::require_lab(client.base_url(), "ro search").await {
        return c;
    }
    let spin = theme::Spinner::start("searching the registry");
    let got = client.search_registry(query, 50).await;
    spin.stop();
    match got {
        Ok(page) => {
            if render::json_mode() {
                render::print_raw(&serde_json::to_value(&page.items).unwrap_or_default());
                return 0;
            }
            let t = Theme::detect();
            println!();
            if page.items.is_empty() {
                println!("  {}", t.dim(&format!("No listings for '{query}'.")));
                println!();
                return 0;
            }
            let rows: Vec<Vec<String>> = page
                .items
                .iter()
                .map(|l| {
                    vec![
                        t.ice_bold(l.name()),
                        t.dim(l.class()),
                        t.dim(l.provider()),
                        if l.probe_verified.unwrap_or(false) {
                            t.ok("verified")
                        } else {
                            String::new()
                        },
                        t.text(&first_sentence(l.description.as_deref().unwrap_or(""))),
                    ]
                })
                .collect();
            print!(
                "{}",
                render::table(&t, &["name", "class", "provider", "", "about"], &rows)
            );
            println!();
            println!(
                "  {}",
                t.faint(&format!(
                    "{} of {} · ro info <name> · ro run <name>",
                    page.items.len(),
                    page.total_count
                ))
            );
            println!();
            0
        }
        Err(e) => {
            eprintln!("registry search failed: {e}");
            1
        }
    }
}

/// `ro info <name>` — the top registry match.
pub async fn info(client: &RokhaClient, name: &str) -> i32 {
    if let Err(c) = crate::gate::require_lab(client.base_url(), "ro info").await {
        return c;
    }
    match client.search_registry(name, 1).await {
        Ok(page) => match page.items.first() {
            Some(l) => {
                if render::json_mode() {
                    render::print_raw(&serde_json::to_value(l).unwrap_or_default());
                    return 0;
                }
                let t = Theme::detect();
                println!();
                println!("  {}", t.frost(l.name()));
                println!("  {}", t.kv("class", l.class()));
                println!("  {}", t.kv("provider", l.provider()));
                if let Some(v) = &l.version {
                    println!("  {}", t.kv("version", v));
                }
                if let Some(a) = &l.author {
                    println!("  {}", t.kv("author", a));
                }
                if !l.tags.is_empty() {
                    println!("  {}", t.kv("tags", &l.tags.join(", ")));
                }
                println!(
                    "  {}",
                    t.kv("verified", &l.probe_verified.unwrap_or(false).to_string())
                );
                if let Some(d) = &l.description {
                    println!();
                    for line in wrap(d.trim(), render::term_width().saturating_sub(6)) {
                        println!("  {}", t.text(&line));
                    }
                }
                println!();
                0
            }
            None => {
                println!("No listing found matching '{name}'.");
                1
            }
        },
        Err(e) => {
            eprintln!("Failed to look up '{name}': {e}");
            1
        }
    }
}
