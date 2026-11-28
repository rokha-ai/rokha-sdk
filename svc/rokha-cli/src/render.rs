//! Output helpers: colored JSON, column tables sized to the terminal, and
//! the `--json` switch every value command honours.

use crate::theme::{self, Theme};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};

static JSON_MODE: AtomicBool = AtomicBool::new(false);

pub fn set_json(on: bool) {
    JSON_MODE.store(on, Ordering::Relaxed);
}

/// `--json`: print raw JSON for scripts and agents, no decoration.
pub fn json_mode() -> bool {
    JSON_MODE.load(Ordering::Relaxed)
}

pub fn print_raw(v: &Value) {
    println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
}

pub fn term_width() -> usize {
    crossterm::terminal::size()
        .map(|(w, _)| w as usize)
        .unwrap_or(100)
        .clamp(60, 160)
}

/// Pretty, colored JSON. Strings longer than `max_str` are cut (0 = never).
pub fn json(t: &Theme, v: &Value, max_str: usize) -> String {
    let mut out = String::new();
    walk(t, v, 0, max_str, &mut out);
    out
}

fn walk(t: &Theme, v: &Value, depth: usize, max_str: usize, out: &mut String) {
    let ind = "  ".repeat(depth);
    match v {
        Value::Object(m) if m.is_empty() => out.push_str(&t.faint("{}")),
        Value::Array(a) if a.is_empty() => out.push_str(&t.faint("[]")),
        Value::Object(m) => {
            out.push_str(&t.faint("{"));
            out.push('\n');
            let n = m.len();
            for (i, (k, val)) in m.iter().enumerate() {
                out.push_str(&ind);
                out.push_str("  ");
                out.push_str(&t.ice(&serde_json::to_string(k).unwrap_or_default()));
                out.push_str(&t.faint(": "));
                walk(t, val, depth + 1, max_str, out);
                if i + 1 < n {
                    out.push_str(&t.faint(","));
                }
                out.push('\n');
            }
            out.push_str(&ind);
            out.push_str(&t.faint("}"));
        }
        Value::Array(a) => {
            out.push_str(&t.faint("["));
            out.push('\n');
            let n = a.len();
            for (i, val) in a.iter().enumerate() {
                out.push_str(&ind);
                out.push_str("  ");
                walk(t, val, depth + 1, max_str, out);
                if i + 1 < n {
                    out.push_str(&t.faint(","));
                }
                out.push('\n');
            }
            out.push_str(&ind);
            out.push_str(&t.faint("]"));
        }
        Value::String(s) => {
            let s = if max_str > 0 && s.chars().count() > max_str {
                format!(
                    "{}… (+{} chars)",
                    s.chars().take(max_str).collect::<String>(),
                    s.chars().count() - max_str
                )
            } else {
                s.clone()
            };
            out.push_str(&t.text(&serde_json::to_string(&s).unwrap_or_default()));
        }
        Value::Number(n) => out.push_str(&t.amber(&n.to_string())),
        Value::Bool(b) => out.push_str(&t.ok(&b.to_string())),
        Value::Null => out.push_str(&t.faint("null")),
    }
}

/// A plain column table. The LAST column takes whatever width is left and is
/// cut to fit; cells may carry color.
pub fn table(t: &Theme, headers: &[&str], rows: &[Vec<String>]) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let cols = headers.len();
    let mut widths: Vec<usize> = headers.iter().map(|h| h.chars().count()).collect();
    for r in rows {
        for (i, c) in r.iter().enumerate().take(cols) {
            widths[i] = widths[i].max(theme::vis_len(c)).min(40);
        }
    }
    let used: usize = widths[..cols - 1].iter().map(|w| w + 2).sum::<usize>() + 2;
    widths[cols - 1] = term_width().saturating_sub(used).max(12);

    let mut out = String::new();
    let head: Vec<String> = headers
        .iter()
        .enumerate()
        .map(|(i, h)| pad(&t.dim(&h.to_uppercase()), widths[i]))
        .collect();
    out.push_str(&format!("  {}\n", head.join("  ").trim_end()));
    for r in rows {
        let cells: Vec<String> = (0..cols)
            .map(|i| {
                let c = r.get(i).cloned().unwrap_or_default();
                let c = if theme::vis_len(&c) > widths[i] {
                    // Only plain cells are cut; colored cells are short by design.
                    if c.contains('\x1b') {
                        c
                    } else {
                        theme::trunc(&c, widths[i])
                    }
                } else {
                    c
                };
                if i + 1 == cols {
                    c
                } else {
                    pad(&c, widths[i])
                }
            })
            .collect();
        out.push_str(&format!("  {}\n", cells.join("  ")));
    }
    out
}

fn pad(s: &str, w: usize) -> String {
    let n = theme::vis_len(s);
    if n >= w {
        s.to_string()
    } else {
        format!("{s}{}", " ".repeat(w - n))
    }
}

/// First string found at any of the paths (`a.b` dotted).
pub fn s(v: &Value, paths: &[&str]) -> String {
    for p in paths {
        let mut cur = v;
        let mut ok = true;
        for seg in p.split('.') {
            match cur.get(seg) {
                Some(n) => cur = n,
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if !ok {
            continue;
        }
        match cur {
            Value::String(x) if !x.is_empty() => return x.clone(),
            Value::Number(n) => return n.to_string(),
            Value::Bool(b) => return b.to_string(),
            _ => {}
        }
    }
    String::new()
}

/// The first array found at any of the keys (or the value itself).
pub fn arr<'a>(v: &'a Value, keys: &[&str]) -> &'a [Value] {
    if let Some(a) = v.as_array() {
        return a;
    }
    for k in keys {
        let mut cur = v;
        let mut ok = true;
        for seg in k.split('.') {
            match cur.get(seg) {
                Some(n) => cur = n,
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            if let Some(a) = cur.as_array() {
                return a;
            }
        }
    }
    &[]
}

/// `2026-11-28T17:20:28.236Z` → `11-28 17:20`.
pub fn when(ts: &str) -> String {
    if ts.len() >= 16 && ts.as_bytes().get(10) == Some(&b'T') {
        format!("{} {}", &ts[5..10], &ts[11..16])
    } else {
        ts.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn plain() -> Theme {
        Theme {
            mode: crate::theme::ColorMode::Plain,
            unicode: true,
        }
    }

    #[test]
    fn json_renders_and_cuts_long_strings() {
        let out = json(
            &plain(),
            &json!({"a": "x".repeat(50), "b": [1, true, null]}),
            10,
        );
        assert!(out.contains("(+40 chars)"));
        assert!(out.contains("true"));
        let back = json(&plain(), &json!({"k": "v"}), 0);
        assert_eq!(
            serde_json::from_str::<Value>(&back).unwrap(),
            json!({"k": "v"})
        );
    }

    #[test]
    fn s_and_arr_walk_dotted_paths() {
        let v = json!({"market": {"items": [{"title": "Hunt"}]}, "n": 3});
        assert_eq!(arr(&v, &["items", "market.items"]).len(), 1);
        assert_eq!(s(&v, &["missing", "n"]), "3");
        assert_eq!(when("2026-11-28T17:20:28.236Z"), "11-28 17:20");
    }

    #[test]
    fn table_columns_line_up() {
        let t = plain();
        let out = table(
            &t,
            &["a", "b"],
            &[
                vec!["x".into(), "1".into()],
                vec!["long".into(), "2".into()],
            ],
        );
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[1].find('1'), lines[2].find('2'));
    }
}
