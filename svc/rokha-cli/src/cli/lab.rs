//! The Lab from the terminal: the Desk (board + cards), the Crew, Projects,
//! Objectives, media and schedules. Every command is one MCP tool call as the
//! signed-in account, so the terminal and the Lab tab see the same board.

use super::common::{self, Lab};
use crate::render::{self, arr, s, when};
use crate::theme::{self, Theme};
use serde_json::{json, Map, Value};

pub const COLUMNS: [&str; 9] = [
    "inbox",
    "needs_you",
    "researching",
    "needs_code",
    "building",
    "testing",
    "content",
    "selling",
    "done",
];

fn with_project(mut args: Value, project: &Option<String>) -> Value {
    if let (Some(p), Some(m)) = (project, args.as_object_mut()) {
        m.insert("project".into(), json!(p));
    }
    args
}

fn column_title(c: &str) -> String {
    match c {
        "needs_you" => "Needs you".into(),
        "needs_code" => "Needs code".into(),
        other => {
            let mut s = other.to_string();
            if let Some(f) = s.get_mut(0..1) {
                f.make_ascii_uppercase();
            }
            s
        }
    }
}

fn column_color(t: &Theme, c: &str, s: &str) -> String {
    match c {
        "needs_you" => t.amber(s),
        "done" => t.ok(s),
        "inbox" => t.dim(s),
        _ => t.ice(s),
    }
}

/// `ro lab` — the one-screen digest: plan, board counts, projects, agents.
pub async fn digest(base: &str) -> i32 {
    let lab = match common::lab(base, "ro desk").await {
        Ok(l) => l,
        Err(c) => return c,
    };
    let spin = theme::Spinner::start("reading your Desk");
    let (board, projects, agents, schedules) = tokio::join!(
        lab.mcp.call("board_cards", json!({})),
        lab.mcp.call("project_list", json!({})),
        lab.mcp.call("agents_mine", json!({})),
        lab.mcp.call("schedule_list", json!({})),
    );
    spin.stop();
    let pick = |r: Result<crate::mcp::client::ToolOut, String>| {
        r.ok().map(|o| o.value).unwrap_or(Value::Null)
    };
    let (board, projects, agents, schedules) =
        (pick(board), pick(projects), pick(agents), pick(schedules));

    if render::json_mode() {
        render::print_raw(&json!({
            "access": lab.session.access, "board": board, "projects": projects,
            "agents": agents, "schedules": schedules,
        }));
        return 0;
    }
    let t = Theme::detect();
    println!();
    println!("{}", super::home::account_card(&t, &lab.session));
    println!();

    let cards = arr(&board, &["cards"]);
    println!("{}", t.rule(&format!("Desk · {} cards", cards.len())));
    let mut line = Vec::new();
    for c in COLUMNS {
        let n = cards.iter().filter(|k| s(k, &["column"]) == c).count();
        if n > 0 {
            line.push(format!(
                "{} {}",
                column_color(&t, c, &n.to_string()),
                t.dim(&column_title(c))
            ));
        }
    }
    if line.is_empty() {
        println!(
            "  {}",
            t.dim("Empty. Add a card: ro card add \"title\" \"what it is\"")
        );
    } else {
        println!("  {}", line.join(&t.faint("  ·  ")));
    }
    let waiting: Vec<&Value> = cards
        .iter()
        .filter(|k| s(k, &["column"]) == "needs_you")
        .collect();
    for k in waiting.iter().take(5) {
        println!(
            "  {} {}  {}",
            t.amber("●"),
            t.text(&theme::trunc(&s(k, &["title"]), 60)),
            t.faint(&short_id(&s(k, &["id"])))
        );
    }
    println!();

    let current = s(&projects, &["current.name"]);
    let plist = arr(&projects, &["projects"]);
    println!("{}", t.rule(&format!("Desks · {}", plist.len().max(1))));
    println!(
        "  {} {}",
        t.dim("open"),
        t.ice_bold(if current.is_empty() {
            "default"
        } else {
            &current
        })
    );
    for p in plist.iter().take(6) {
        let auto = p
            .get("automated")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        println!(
            "  {} {} {}",
            t.faint("·"),
            t.text(&s(p, &["name"])),
            if auto {
                t.ok("automated")
            } else {
                t.faint("manual")
            }
        );
    }
    println!();

    let alist = arr(&agents, &["agents"]);
    let slist = arr(&schedules, &["schedules"]);
    println!("{}", t.rule("Yours"));
    println!(
        "  {} agents  {} schedules  {}",
        t.frost(&alist.len().to_string()),
        t.frost(&slist.len().to_string()),
        t.faint("· ro agents · ro schedules · ro rigs")
    );
    println!();
    println!(
        "  {}",
        t.dim(&format!(
            "Open it in the browser: ro open desk  ({}/desk)",
            site(base)
        ))
    );
    println!();
    0
}

pub fn site(base: &str) -> String {
    let b = base.trim_end_matches('/');
    b.replace("://api.", "://")
}

fn short_id(id: &str) -> String {
    id.chars().take(8).collect()
}

/// `ro board`
pub async fn board(
    base: &str,
    column: Option<String>,
    kind: Option<String>,
    project: Option<String>,
    query: Option<String>,
) -> i32 {
    let lab = match common::lab(base, "ro cards").await {
        Ok(l) => l,
        Err(c) => return c,
    };
    let mut args = Map::new();
    if let Some(c) = &column {
        args.insert("column".into(), json!(c));
    }
    if let Some(k) = &kind {
        args.insert("kind".into(), json!(k));
    }
    if let Some(q) = &query {
        args.insert("query".into(), json!(q));
    }
    let args = with_project(Value::Object(args), &project);
    let v = match lab.call("board_cards", args, "reading the cards").await {
        Ok(v) => v,
        Err(c) => return c,
    };
    common::show(&v, |t, v| {
        let cards = arr(v, &["cards"]);
        println!();
        if cards.is_empty() {
            println!(
                "  {}",
                t.dim("No cards here. Add one: ro card add \"title\" \"what it is\"")
            );
            println!();
            return;
        }
        for c in COLUMNS {
            let mine: Vec<&Value> = cards.iter().filter(|k| s(k, &["column"]) == c).collect();
            if mine.is_empty() {
                continue;
            }
            println!(
                "{}",
                column_color(t, c, &format!("{} {}", t.arrow(), column_title(c)))
                    + &t.faint(&format!("  {}", mine.len()))
            );
            for k in mine {
                let kind = s(k, &["kind"]);
                let who = s(k, &["seat", "assignee.name", "owner_label"]);
                println!(
                    "    {}  {}  {}",
                    t.faint(&short_id(&s(k, &["id"]))),
                    t.text(&theme::trunc(&s(k, &["title"]), 64)),
                    t.dim(
                        &[kind, who]
                            .iter()
                            .filter(|x| !x.is_empty())
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(" · ")
                    )
                );
            }
            println!();
        }
        println!("  {}", t.faint("ro card show <id> · ro card move <id> <column> \"why\" · ro card reply <id> \"text\""));
        println!();
    });
    0
}

/// Resolve a short card id (first 8 chars) against the board.
async fn full_card_id(lab: &Lab, id: &str, project: &Option<String>) -> Result<String, i32> {
    if id.len() >= 32 {
        return Ok(id.to_string());
    }
    let v = lab
        .call(
            "board_cards",
            with_project(json!({}), project),
            "finding the card",
        )
        .await?;
    let hits: Vec<String> = arr(&v, &["cards"])
        .iter()
        .map(|k| s(k, &["id"]))
        .filter(|full| full.starts_with(id))
        .collect();
    match hits.len() {
        1 => Ok(hits[0].clone()),
        0 => {
            eprintln!("No card on this Desk starts with '{id}'. `ro cards` lists them.");
            Err(1)
        }
        _ => {
            eprintln!("'{id}' matches {} cards; give more of the id.", hits.len());
            Err(1)
        }
    }
}

pub enum CardAction {
    Add {
        title: String,
        body: String,
        column: Option<String>,
        kind: Option<String>,
        seat: Option<String>,
    },
    Show {
        id: String,
    },
    Move {
        id: String,
        column: String,
        reason: String,
    },
    Reply {
        id: String,
        text: String,
    },
    Propose {
        id: String,
        column: String,
        reason: String,
    },
}

/// `ro card …`
pub async fn card(base: &str, action: CardAction, project: Option<String>) -> i32 {
    let lab = match common::lab(base, "ro card").await {
        Ok(l) => l,
        Err(c) => return c,
    };
    match action {
        CardAction::Add {
            title,
            body,
            column,
            kind,
            seat,
        } => {
            let mut a = json!({ "title": title, "body": body });
            if let Some(c) = column {
                a["column"] = json!(c);
            }
            if let Some(k) = kind {
                a["kind"] = json!(k);
            }
            if let Some(s) = seat {
                a["seat"] = json!(s);
            }
            match lab
                .call(
                    "board_card_create",
                    with_project(a, &project),
                    "adding the card",
                )
                .await
            {
                Ok(v) => {
                    common::show(&v, |t, v| {
                        let id = s(v, &["id", "card.id", "item.id"]);
                        println!("{} card added {}", t.check(), t.faint(&id));
                    });
                    0
                }
                Err(c) => c,
            }
        }
        CardAction::Show { id } => {
            let id = match full_card_id(&lab, &id, &project).await {
                Ok(i) => i,
                Err(c) => return c,
            };
            let v = match lab
                .call(
                    "board_cards",
                    with_project(json!({}), &project),
                    "reading the card",
                )
                .await
            {
                Ok(v) => v,
                Err(c) => return c,
            };
            let card = arr(&v, &["cards"])
                .iter()
                .find(|k| s(k, &["id"]) == id)
                .cloned()
                .unwrap_or(Value::Null);
            common::show(&card, |t, k| {
                println!();
                println!("  {}", t.frost(&s(k, &["title"])));
                println!(
                    "  {}",
                    t.dim(&format!(
                        "{} · {} · {}",
                        column_title(&s(k, &["column"])),
                        s(k, &["kind"]),
                        when(&s(k, &["updated_at", "created_at"]))
                    ))
                );
                let body = s(k, &["body"]);
                if !body.is_empty() {
                    println!();
                    for l in body.lines() {
                        println!("  {}", t.text(l));
                    }
                }
                let replies = arr(k, &["replies", "notes"]);
                if !replies.is_empty() {
                    println!();
                    println!("{}", t.rule("Replies"));
                    for r in replies {
                        println!(
                            "  {} {}",
                            t.ice(&s(r, &["by", "author", "who"])),
                            t.text(&s(r, &["text", "body"]))
                        );
                    }
                }
                println!();
            });
            0
        }
        CardAction::Move { id, column, reason } => {
            let id = match full_card_id(&lab, &id, &project).await {
                Ok(i) => i,
                Err(c) => return c,
            };
            match lab
                .call(
                    "board_card_move",
                    with_project(
                        json!({ "id": id, "column": column, "reason": reason }),
                        &project,
                    ),
                    "moving the card",
                )
                .await
            {
                Ok(v) => {
                    common::show(&v, |t, _| {
                        println!(
                            "{} moved to {}",
                            t.check(),
                            t.ice_bold(&column_title(&column))
                        )
                    });
                    0
                }
                Err(c) => c,
            }
        }
        CardAction::Propose { id, column, reason } => {
            let id = match full_card_id(&lab, &id, &project).await {
                Ok(i) => i,
                Err(c) => return c,
            };
            match lab
                .call(
                    "board_propose",
                    with_project(
                        json!({ "id": id, "column": column, "reason": reason }),
                        &project,
                    ),
                    "proposing",
                )
                .await
            {
                Ok(v) => {
                    common::show(&v, |t, _| {
                        println!(
                            "{} proposed {} · Rokha or you on the Desk decides",
                            t.check(),
                            t.ice_bold(&column_title(&column))
                        )
                    });
                    0
                }
                Err(c) => c,
            }
        }
        CardAction::Reply { id, text } => {
            let id = match full_card_id(&lab, &id, &project).await {
                Ok(i) => i,
                Err(c) => return c,
            };
            match lab
                .call(
                    "board_card_reply",
                    with_project(json!({ "id": id, "text": text }), &project),
                    "replying",
                )
                .await
            {
                Ok(v) => {
                    common::show(&v, |t, _| println!("{} reply posted", t.check()));
                    0
                }
                Err(c) => c,
            }
        }
    }
}

/// `ro crew` — the seats, the coordinator and what is next.
pub async fn crew(base: &str, project: Option<String>, start: Option<String>) -> i32 {
    let lab = match common::lab(base, "ro seats").await {
        Ok(l) => l,
        Err(c) => return c,
    };
    if let Some(goal) = start {
        return match lab
            .call(
                "crew_start",
                with_project(json!({ "goal": goal }), &project),
                "starting your agents",
            )
            .await
        {
            Ok(v) => {
                common::show(&v, |t, _| {
                    println!(
                        "{} your agents are on it. Watch them work: ro cards",
                        t.check()
                    )
                });
                0
            }
            Err(c) => c,
        };
    }
    let v = match lab
        .call(
            "crew_guide",
            with_project(json!({}), &project),
            "reading your agent seats",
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
            t.rule(&format!("Agent seats · {}", s(v, &["project.name"])))
        );
        println!(
            "  {} {}",
            t.dim("Keeper"),
            t.ice_bold(&s(v, &["coordinator.who"]))
        );
        let seats = arr(v, &["seats", "seat_request.seats"]);
        let rows: Vec<Vec<String>> = seats
            .iter()
            .map(|st| {
                let status = s(st, &["status"]);
                vec![
                    t.ice(&s(st, &["title", "position"])),
                    t.text(&s(st, &["occupant", "holder", "as"])),
                    if status == "active" {
                        t.ok(&status)
                    } else {
                        t.faint(&status)
                    },
                ]
            })
            .collect();
        if !rows.is_empty() {
            println!();
            print!(
                "{}",
                render::table(t, &["seat", "held by", "status"], &rows)
            );
        }
        let objectives = arr(v, &["objectives"]);
        println!();
        println!("{}", t.rule(&format!("Objectives · {}", objectives.len())));
        if objectives.is_empty() {
            println!(
                "  {}",
                t.dim("None yet. Give your agents one goal: ro seats --start \"…\"")
            );
        }
        for o in objectives {
            println!("  {} {}", t.ice("◆"), t.text(&s(o, &["title", "text"])));
        }
        println!();
    });
    0
}

/// `ro objective add|remove`
pub async fn objective(
    base: &str,
    add: Option<String>,
    remove: Option<String>,
    project: Option<String>,
) -> i32 {
    let lab = match common::lab(base, "ro objective").await {
        Ok(l) => l,
        Err(c) => return c,
    };
    let args = match (add, remove) {
        (Some(text), _) => json!({ "objective": { "title": text, "text": text } }),
        (None, Some(id)) => json!({ "objective_remove": id }),
        _ => {
            eprintln!("ro objective --add \"…\" or --remove <id>");
            return 1;
        }
    };
    match lab
        .call("board_settings", with_project(args, &project), "saving")
        .await
    {
        Ok(v) => {
            common::show(&v, |t, _| {
                println!("{} objectives saved · ro seats shows them", t.check())
            });
            0
        }
        Err(c) => c,
    }
}

/// `ro projects` / `ro project switch|new`
pub async fn projects(base: &str, switch: Option<String>, new: Option<String>) -> i32 {
    let lab = match common::lab(base, "ro desks").await {
        Ok(l) => l,
        Err(c) => return c,
    };
    if let Some(name) = new {
        return match lab
            .call(
                "project_create",
                json!({ "name": name }),
                "creating the Desk",
            )
            .await
        {
            Ok(v) => {
                common::show(&v, |t, v| {
                    println!(
                        "{} Desk {} created",
                        t.check(),
                        t.ice_bold(&s(v, &["project.name", "name"]))
                    )
                });
                0
            }
            Err(c) => c,
        };
    }
    if let Some(id) = switch {
        return match lab
            .call("project_switch", json!({ "id": id }), "switching")
            .await
        {
            Ok(v) => {
                common::show(&v, |t, _| {
                    println!("{} switched. Your browser follows.", t.check())
                });
                0
            }
            Err(c) => c,
        };
    }
    let v = match lab
        .call("project_list", json!({}), "reading your Desks")
        .await
    {
        Ok(v) => v,
        Err(c) => return c,
    };
    common::show(&v, |t, v| {
        let current = s(v, &["current.id"]);
        let rows: Vec<Vec<String>> = arr(v, &["projects"])
            .iter()
            .map(|p| {
                let id = s(p, &["id"]);
                let here = !id.is_empty() && id == current;
                vec![
                    if here { t.ok("●") } else { t.faint("·") },
                    t.text(&s(p, &["name"])),
                    if p.get("automated")
                        .and_then(|x| x.as_bool())
                        .unwrap_or(false)
                    {
                        t.ok("automated")
                    } else {
                        t.faint("manual")
                    },
                    t.faint(&id),
                ]
            })
            .collect();
        println!();
        print!("{}", render::table(t, &["", "desk", "loop", "id"], &rows));
        println!();
        println!(
            "  {}",
            t.faint(&format!(
                "{} of {} · ro desks --switch <id> · ro desks --new \"name\"",
                rows.len(),
                s(v, &["limit"])
            ))
        );
        println!();
    });
    0
}

/// `ro media`
pub async fn media(base: &str, kind: Option<String>) -> i32 {
    let lab = match common::lab(base, "ro media").await {
        Ok(l) => l,
        Err(c) => return c,
    };
    let args = match kind {
        Some(k) => json!({ "kind": k }),
        None => json!({}),
    };
    let v = match lab.call("media_list", args, "reading your media").await {
        Ok(v) => v,
        Err(c) => return c,
    };
    common::show(&v, |t, v| {
        let items = arr(v, &["items", "media", "data"]);
        println!();
        if items.is_empty() {
            println!("  {}", t.dim("No media yet. Upload or generate in your Desk's Media tab, or `ro call media_generate …`."));
            println!();
            return;
        }
        let rows: Vec<Vec<String>> = items
            .iter()
            .map(|m| {
                vec![
                    t.ice(&s(m, &["kind"])),
                    t.text(&s(m, &["name", "title", "filename"])),
                    t.dim(&s(m, &["url", "public_url", "link"])),
                ]
            })
            .collect();
        print!("{}", render::table(t, &["kind", "name", "link"], &rows));
        println!();
    });
    0
}

/// `ro schedules`
pub async fn schedules(base: &str) -> i32 {
    let lab = match common::lab(base, "ro schedules").await {
        Ok(l) => l,
        Err(c) => return c,
    };
    let v = match lab
        .call("schedule_list", json!({}), "reading your schedules")
        .await
    {
        Ok(v) => v,
        Err(c) => return c,
    };
    common::show(&v, |t, v| {
        let list = arr(v, &["schedules"]);
        println!();
        if list.is_empty() {
            println!("  {}", t.dim("No schedules. Put a rig on a clock: ro call schedule_create rig_id=<id> cadence=daily"));
            println!();
            return;
        }
        let rows: Vec<Vec<String>> = list
            .iter()
            .map(|x| {
                let on = x.get("enabled").and_then(|e| e.as_bool()).unwrap_or(true);
                vec![
                    if on { t.ok("on") } else { t.faint("paused") },
                    t.text(&s(x, &["name", "rig_name", "rig_id"])),
                    t.ice(&s(x, &["cadence"])),
                    t.dim(&when(&s(x, &["next_run_at", "next_run"]))),
                    t.dim(&s(x, &["last_status"])),
                ]
            })
            .collect();
        print!(
            "{}",
            render::table(t, &["", "schedule", "cadence", "next", "last"], &rows)
        );
        println!();
    });
    0
}

/// `ro computer …`: the Desk's cloud computer, through the same tools the
/// Lab and the Crew use. A command returns when it finishes; nothing streams.
pub async fn computer(base: &str, action: Option<crate::ComputerAction>) -> i32 {
    use crate::ComputerAction as A;
    let lab = match common::lab(base, "ro computer").await {
        Ok(l) => l,
        Err(c) => return c,
    };
    let (tool, args, doing) = match action.unwrap_or(A::Status) {
        A::Status => ("computer_status", json!({}), "reading your Desk computer"),
        A::Start => ("computer_start", json!({}), "waking your Desk computer"),
        A::Stop => (
            "computer_stop",
            json!({}),
            "saving your files and putting it to sleep",
        ),
        A::Activity => ("computer_activity", json!({}), "reading what ran"),
        A::Run { command } => (
            "computer_run",
            json!({ "command": command.join(" ") }),
            "running it on your Desk computer",
        ),
        A::Sh { command } => (
            "computer_run",
            json!({ "command": command.join(" "), "shell": true }),
            "running it in the Desk computer's shell",
        ),
    };
    let v = match lab.call(tool, args, doing).await {
        Ok(v) => v,
        Err(c) => return c,
    };
    let ok = v.get("ok").and_then(|x| x.as_bool()).unwrap_or(true);
    common::show(&v, |t, v| {
        println!();
        if !ok {
            let why = s(v, &["message", "error"]);
            println!(
                "  {}",
                t.text(if why.is_empty() {
                    "That was refused."
                } else {
                    &why
                })
            );
            println!();
            return;
        }
        match tool {
            "computer_run" => {
                let out = s(v, &["output"]);
                if out.is_empty() {
                    println!(
                        "  {}",
                        t.dim(&format!(
                            "status {}: read it with ro computer activity",
                            s(v, &["status"])
                        ))
                    );
                } else {
                    println!("{}", t.text(out.trim_end()));
                }
                let cwd = s(v, &["cwd"]);
                if !cwd.is_empty() {
                    println!("  {}", t.dim(&cwd));
                }
            }
            "computer_activity" => {
                let rows: Vec<Vec<String>> = arr(v, &["activity", "items", "commands"])
                    .iter()
                    .map(|x| {
                        vec![
                            t.dim(&s(x, &["status"])),
                            t.ice(&s(x, &["by", "who"])),
                            t.text(&s(x, &["command", "label"])),
                        ]
                    })
                    .collect();
                if rows.is_empty() {
                    println!("  {}", t.dim("Nothing has run yet."));
                } else {
                    print!("{}", render::table(t, &["", "by", "command"], &rows));
                }
            }
            _ => {
                let c = v.get("computer").cloned().unwrap_or(Value::Null);
                let state = s(&c, &["state"]);
                println!(
                    "  {}  {}",
                    if state == "awake" {
                        t.ok("awake")
                    } else {
                        t.dim(if state.is_empty() { "asleep" } else { &state })
                    },
                    t.dim(&{
                        let size = s(v, &["size"]);
                        if size.is_empty() {
                            String::new()
                        } else {
                            format!("size {size}")
                        }
                    }),
                );
                if let Some(m) = v.get("minutes") {
                    let n = |k: &str| {
                        m.get(k)
                            .and_then(|x| x.as_f64())
                            .map(|x| format!("{x:.0}"))
                            .unwrap_or_default()
                    };
                    let left = n("left");
                    println!(
                        "  {}",
                        t.dim(&if left.is_empty() {
                            format!("minutes used {}", n("used"))
                        } else {
                            format!("minutes used {}  left {left}", n("used"))
                        })
                    );
                }
                let note = s(v, &["note"]);
                if !note.is_empty() {
                    println!("  {}", t.text(&note));
                }
                if state == "starting" {
                    println!("  {}", t.dim("It takes about 20 seconds to wake."));
                }
                println!(
                    "  {}",
                    t.dim("ro computer start · run <command> · sh <command> · activity · stop")
                );
            }
        }
        println!();
    });
    if ok {
        0
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_columns_match_the_server_list() {
        // board_cards' column enum on prod, 2026-11-28.
        assert_eq!(COLUMNS.len(), 9);
        assert!(COLUMNS.contains(&"needs_you") && COLUMNS.contains(&"content"));
    }

    #[test]
    fn the_site_drops_the_api_host() {
        assert_eq!(site("https://api.rokha.ai"), "https://rokha.ai");
        assert_eq!(site("http://localhost:3000/"), "http://localhost:3000");
    }
}
