//! The Rokha terminal theme: "seeds on the wind", now with the Lab's wordmark.
//!
//! Rokha is Aramaic for breath/wind, and the platform mark is a seed. The
//! launch banner is a dandelion head breathing (inhale, exhale) beside the
//! ROKHA wordmark, a light sweeping across it while loose seeds drift
//! downwind. Ice-cyan on the terminal's own background, the same Void HUD
//! accent as rokha.ai.
//!
//! Zero dependencies, and it degrades honestly: NO_COLOR / TERM=dumb / piped
//! stdout get plain text, non-UTF-8 locales get pure ASCII, `RO_NO_ANIM=1` (or
//! any of the above) skips the animation. Scriptable output (`--json`,
//! `ro status`, `ro version`) never prints the banner.

use std::io::{IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ColorMode {
    Truecolor,
    Ansi256,
    Plain,
}

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub mode: ColorMode,
    pub unicode: bool,
}

// The Void HUD palette (hecate `_palette.scss` accents), with xterm-256
// fallbacks chosen by eye against the same swatches.
pub const ICE: (u8, u8, u8) = (111, 212, 234); // #6fd4ea → 117
pub const ICE_DIM: (u8, u8, u8) = (62, 168, 199); // #3ea8c7 → 74
pub const FROST: (u8, u8, u8) = (206, 243, 252); // #cef3fc → 195
pub const SLATE: (u8, u8, u8) = (110, 131, 145); // #6e8391 → 66
pub const FAINT: (u8, u8, u8) = (61, 82, 96); // #3d5260 → 240
pub const AMBER: (u8, u8, u8) = (224, 176, 96); // #e0b060 → 179
pub const GREEN: (u8, u8, u8) = (99, 207, 150); // #63cf96 → 78
pub const RED: (u8, u8, u8) = (232, 110, 110); // #e86e6e → 167
pub const TEXT: (u8, u8, u8) = (214, 226, 232); // #d6e2e8 → 253

fn idx256(rgb: (u8, u8, u8)) -> u8 {
    match rgb {
        ICE => 117,
        ICE_DIM => 74,
        FROST => 195,
        SLATE => 66,
        FAINT => 240,
        AMBER => 179,
        GREEN => 78,
        RED => 167,
        TEXT => 253,
        _ => 117,
    }
}

fn lerp(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

impl Theme {
    pub fn detect() -> Self {
        Self::detect_for(std::io::stdout().is_terminal())
    }

    /// Theme for stderr (spinners, warnings): colored when stderr is a TTY.
    pub fn detect_err() -> Self {
        Self::detect_for(std::io::stderr().is_terminal())
    }

    fn detect_for(is_tty: bool) -> Self {
        let plain = std::env::var_os("NO_COLOR").is_some()
            || std::env::var("TERM").map(|t| t == "dumb").unwrap_or(false)
            || !is_tty;
        let mode = if plain {
            ColorMode::Plain
        } else if std::env::var("COLORTERM")
            .map(|c| c.contains("truecolor") || c.contains("24bit"))
            .unwrap_or(false)
        {
            ColorMode::Truecolor
        } else {
            ColorMode::Ansi256
        };
        let unicode = ["LC_ALL", "LC_CTYPE", "LANG"]
            .iter()
            .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
            .map(|v| v.to_lowercase().contains("utf"))
            .unwrap_or(true);
        Theme { mode, unicode }
    }

    pub fn plain(&self) -> bool {
        self.mode == ColorMode::Plain
    }

    /// Foreground escape for a palette color at a brightness (1.0 = rest).
    pub fn fg(&self, rgb: (u8, u8, u8), brightness: f32) -> String {
        match self.mode {
            ColorMode::Plain => String::new(),
            ColorMode::Truecolor => {
                let s = |c: u8| ((c as f32 * brightness).min(255.0)) as u8;
                format!("\x1b[38;2;{};{};{}m", s(rgb.0), s(rgb.1), s(rgb.2))
            }
            ColorMode::Ansi256 => {
                let i = if rgb == ICE || rgb == ICE_DIM {
                    if brightness >= 1.15 {
                        159
                    } else if brightness >= 0.9 {
                        idx256(rgb)
                    } else {
                        74
                    }
                } else {
                    idx256(rgb)
                };
                format!("\x1b[38;5;{i}m")
            }
        }
    }

    /// Escape for any RGB; on 256-color terminals it snaps to the nearest ice
    /// step so gradients still read as one ramp.
    fn fg_rgb(&self, rgb: (u8, u8, u8)) -> String {
        match self.mode {
            ColorMode::Plain => String::new(),
            ColorMode::Truecolor => format!("\x1b[38;2;{};{};{}m", rgb.0, rgb.1, rgb.2),
            ColorMode::Ansi256 => {
                let lum = (rgb.0 as u32 + rgb.1 as u32 + rgb.2 as u32) / 3;
                let i = if lum > 205 {
                    195
                } else if lum > 175 {
                    159
                } else if lum > 140 {
                    117
                } else {
                    74
                };
                format!("\x1b[38;5;{i}m")
            }
        }
    }

    pub fn reset(&self) -> &'static str {
        if self.plain() {
            ""
        } else {
            "\x1b[0m"
        }
    }

    pub fn bold(&self) -> &'static str {
        if self.plain() {
            ""
        } else {
            "\x1b[1m"
        }
    }

    fn paint(&self, rgb: (u8, u8, u8), s: &str) -> String {
        format!("{}{s}{}", self.fg(rgb, 1.0), self.reset())
    }

    pub fn ice(&self, s: &str) -> String {
        self.paint(ICE, s)
    }
    pub fn ice_bold(&self, s: &str) -> String {
        format!("{}{}", self.bold(), self.paint(ICE, s))
    }
    pub fn frost(&self, s: &str) -> String {
        format!("{}{}", self.bold(), self.paint(FROST, s))
    }
    pub fn text(&self, s: &str) -> String {
        self.paint(TEXT, s)
    }
    pub fn dim(&self, s: &str) -> String {
        self.paint(SLATE, s)
    }
    pub fn faint(&self, s: &str) -> String {
        self.paint(FAINT, s)
    }
    pub fn amber(&self, s: &str) -> String {
        self.paint(AMBER, s)
    }
    pub fn ok(&self, s: &str) -> String {
        self.paint(GREEN, s)
    }
    pub fn err(&self, s: &str) -> String {
        self.paint(RED, s)
    }

    /// A left-to-right ice gradient over the text (dim cyan → frost).
    pub fn gradient(&self, s: &str) -> String {
        self.gradient_lit(s, None)
    }

    /// The gradient with an optional light sweep centred on column `lit`.
    fn gradient_lit(&self, s: &str, lit: Option<f32>) -> String {
        if self.plain() {
            return s.to_string();
        }
        let n = s.chars().count().max(2) as f32 - 1.0;
        let mut out = String::new();
        for (i, ch) in s.chars().enumerate() {
            if ch == ' ' {
                out.push(' ');
                continue;
            }
            let t = i as f32 / n;
            let base = if t < 0.5 {
                lerp(ICE_DIM, ICE, t * 2.0)
            } else {
                lerp(ICE, FROST, (t - 0.5) * 2.0)
            };
            let rgb = match lit {
                Some(c) => {
                    let d = (i as f32 - c).abs();
                    if d < 4.0 {
                        lerp(base, (255, 255, 255), (1.0 - d / 4.0) * 0.75)
                    } else {
                        base
                    }
                }
                None => base,
            };
            out.push_str(&self.fg_rgb(rgb));
            out.push(ch);
        }
        out.push_str(self.reset());
        out
    }

    /// The REPL prompt: a seed leaning into the wind.
    pub fn prompt(&self) -> String {
        let mark = if self.unicode { "»" } else { ">" };
        format!(
            "{}{}{mark} {}",
            self.bold(),
            self.fg(ICE, 1.0),
            self.reset()
        )
    }

    /// Rokha's speaking mark in the REPL.
    pub fn seed(&self) -> String {
        self.ice_bold(if self.unicode { "✿" } else { "*" })
    }

    pub fn arrow(&self) -> &'static str {
        if self.unicode {
            "▸"
        } else {
            ">"
        }
    }

    pub fn check(&self) -> String {
        self.ok(if self.unicode { "✓" } else { "ok" })
    }

    pub fn cross(&self) -> String {
        self.err(if self.unicode { "✗" } else { "x" })
    }

    pub fn warn(&self) -> String {
        self.amber(if self.unicode { "⚠" } else { "!" })
    }

    /// Accent color for the ratatui TUI (truecolor when the terminal has it).
    pub fn tui_accent(&self) -> (bool, (u8, u8, u8), u8) {
        (self.mode == ColorMode::Truecolor, ICE, idx256(ICE))
    }

    /// `── title ───────` section rule.
    pub fn rule(&self, title: &str) -> String {
        let (h, _) = self.box_chars();
        let tail = 46usize.saturating_sub(title.chars().count() + 4);
        format!(
            "{} {} {}",
            self.faint(&h.repeat(2)),
            self.ice_bold(title),
            self.faint(&h.repeat(tail))
        )
    }

    /// A two-column key/value line: dim key padded, value as given.
    pub fn kv(&self, key: &str, value: &str) -> String {
        format!("{}  {value}", self.dim(&format!("{key:<12}")))
    }

    fn box_chars(&self) -> (&'static str, [&'static str; 5]) {
        if self.unicode {
            ("─", ["╭", "╮", "╰", "╯", "│"])
        } else {
            ("-", ["+", "+", "+", "+", "|"])
        }
    }

    /// A rounded card with a title in the top border. Lines may carry ANSI.
    pub fn card(&self, title: &str, lines: &[String]) -> String {
        let (h, [tl, tr, bl, br, v]) = self.box_chars();
        let inner = lines
            .iter()
            .map(|l| vis_len(l))
            .max()
            .unwrap_or(0)
            .max(title.chars().count() + 4)
            .max(34);
        let mut out = String::new();
        // top: ╭─ title ───╮  (2 + title + 1 + fill = inner + 2)
        let fill = (inner + 2).saturating_sub(title.chars().count() + 3);
        out.push_str(&format!(
            "  {}{}{}\n",
            self.faint(&format!("{tl}{h} ")),
            self.ice_bold(title),
            self.faint(&format!(" {}{tr}", h.repeat(fill)))
        ));
        for l in lines {
            let pad = inner - vis_len(l);
            out.push_str(&format!(
                "  {} {l}{} {}\n",
                self.faint(v),
                " ".repeat(pad),
                self.faint(v)
            ));
        }
        out.push_str(&format!(
            "  {}",
            self.faint(&format!("{bl}{}{br}", h.repeat(inner + 2)))
        ));
        out
    }
}

/// Visible width of a string: ANSI escapes stripped, one column per char.
pub fn vis_len(s: &str) -> usize {
    let mut n = 0;
    let mut esc = false;
    for c in s.chars() {
        if esc {
            if c.is_ascii_alphabetic() {
                esc = false;
            }
        } else if c == '\x1b' {
            esc = true;
        } else {
            n += 1;
        }
    }
    n
}

/// Shorten a long id or wallet for display: `XsQL…gUXM`.
pub fn short(s: &str) -> String {
    let n = s.chars().count();
    if n <= 16 {
        return s.to_string();
    }
    let head: String = s.chars().take(4).collect();
    let tail: String = s.chars().skip(n - 4).collect();
    format!("{head}…{tail}")
}

/// Truncate to `max` visible chars with an ellipsis; newlines become spaces.
pub fn trunc(s: &str, max: usize) -> String {
    let s = s.replace('\n', " ");
    if s.chars().count() <= max {
        s
    } else {
        format!(
            "{}…",
            s.chars().take(max.saturating_sub(1)).collect::<String>()
        )
    }
}

/// clap's help colors in the Rokha palette.
pub fn clap_styles() -> clap::builder::Styles {
    use clap::builder::styling::{Ansi256Color, AnsiColor, Color, RgbColor, Style};
    let t = Theme::detect();
    let c = |rgb: (u8, u8, u8)| -> Option<Color> {
        match t.mode {
            ColorMode::Truecolor => Some(Color::Rgb(RgbColor(rgb.0, rgb.1, rgb.2))),
            _ => Some(Color::Ansi256(Ansi256Color(idx256(rgb)))),
        }
    };
    clap::builder::Styles::styled()
        .header(Style::new().bold().fg_color(c(ICE)))
        .usage(Style::new().bold().fg_color(c(ICE)))
        .literal(Style::new().bold().fg_color(c(FROST)))
        .placeholder(Style::new().fg_color(c(SLATE)))
        .error(
            Style::new()
                .bold()
                .fg_color(Some(Color::Ansi(AnsiColor::Red))),
        )
        .valid(Style::new().fg_color(c(GREEN)))
        .invalid(Style::new().fg_color(c(AMBER)))
}

/// The header printed above `ro --help`: the wordmark, small and still.
pub fn help_header() -> String {
    let t = Theme::detect();
    if !t.unicode {
        return "  R O K H A   connect to the agent net, from your terminal\n".to_string();
    }
    format!(
        "\n  {}\n  {}   {}\n",
        t.gradient(WORDMARK[0]),
        t.gradient(WORDMARK[1]),
        t.dim("connect to the agent net, from your terminal")
    )
}

// ── a spinner for waits ──────────────────────────────────────────────────

/// A small braille spinner on stderr while a request is out. Silent when
/// stderr is not an interactive color terminal.
pub struct Spinner {
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Spinner {
    pub fn start(msg: &str) -> Self {
        let t = Theme::detect_err();
        let stop = Arc::new(AtomicBool::new(false));
        if t.plain() || !t.unicode || std::env::var_os("RO_NO_ANIM").is_some() {
            return Spinner { stop, handle: None };
        }
        let flag = stop.clone();
        let msg = msg.to_string();
        let handle = std::thread::spawn(move || {
            const F: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
            let started = std::time::Instant::now();
            let mut i = 0usize;
            let mut err = std::io::stderr();
            let _ = write!(err, "\x1b[?25l");
            while !flag.load(Ordering::Relaxed) {
                let secs = started.elapsed().as_secs();
                let clock = if secs >= 2 {
                    t.faint(&format!(" {secs}s"))
                } else {
                    String::new()
                };
                let _ = write!(
                    err,
                    "\r\x1b[2K  {} {}{clock}",
                    t.ice(F[i % F.len()]),
                    t.dim(&msg)
                );
                let _ = err.flush();
                i += 1;
                std::thread::sleep(std::time::Duration::from_millis(80));
            }
            let _ = write!(err, "\r\x1b[2K\x1b[?25h");
            let _ = err.flush();
        });
        Spinner {
            stop,
            handle: Some(handle),
        }
    }

    pub fn stop(mut self) {
        self.finish();
    }

    fn finish(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for Spinner {
    fn drop(&mut self) {
        self.finish();
    }
}

// ── the banner: dandelion + wordmark ─────────────────────────────────────

/// The ROKHA wordmark in half-block letters (two rows, 19 columns).
pub const WORDMARK: [&str; 2] = ["█▀█ █▀█ █▄▀ █ █ ▄▀█", "█▀▄ █▄█ █ █ █▀█ █▀█"];
const SUBTITLE: &str = "CONNECT TO THE AGENT NET";

const BANNER_ROWS: usize = 6;
/// Where the wordmark and the seed field begin.
const FIELD: usize = 24;
const FIELD_END: usize = 64;
/// Loose seeds drifting on the rows above and below the wordmark.
const SEEDS: &[(usize, usize, [char; 3])] = &[
    (0, 26, ['·', '˙', '·']),
    (0, 37, ['˙', '·', '˙']),
    (0, 49, ['✧', '·', '✧']),
    (0, 58, ['·', '·', '˙']),
    (4, 29, ['˙', '˙', '·']),
    (4, 41, ['·', '˙', '·']),
    (4, 53, ['⋆', '·', '⋆']),
];

/// One rendered frame. `breath` in [0, 1] drives ray length and glow; `step`
/// drifts the seeds and moves the light across the wordmark (`usize::MAX` =
/// the still frame: no sweep, seeds at rest).
fn frame(t: &Theme, breath: f32, step: usize, tagline: &str) -> Vec<String> {
    let b = (breath * 2.0).round() as usize;
    let glow = 0.82 + 0.38 * breath;
    let rays = "—".repeat(1 + b);
    let pad = " ".repeat(2usize.saturating_sub(b));

    // The head: every axis glyph sits on column 10 at every breath size.
    let head: [String; 6] = [
        "       .  ✦  .".to_string(),
        "     ·  \\ | /  ·".to_string(),
        format!("    {pad}· {rays} ❁ {rays} ·"),
        "     ·  / | \\  ·".to_string(),
        "       '  |  '".to_string(),
        "          |".to_string(),
    ];

    let still = step == usize::MAX;
    let sweep = if still {
        None
    } else {
        Some(step as f32 * 2.2 - 6.0)
    };
    let drift = if still { 0 } else { step };

    let mut rows = Vec::with_capacity(BANNER_ROWS);
    for (i, base) in head.iter().enumerate() {
        let mut line = String::new();
        for ch in base.chars() {
            match ch {
                '❁' | '✦' => line.push_str(&t.fg(ICE, glow)),
                '—' | '\\' | '/' | '|' | '\'' | '.' => line.push_str(&t.fg(ICE_DIM, glow)),
                '·' => line.push_str(&t.fg(SLATE, glow)),
                _ => {}
            }
            line.push(ch);
        }
        line.push_str(t.reset());
        let head_len = base.chars().count();
        line.push_str(&" ".repeat(FIELD.saturating_sub(head_len)));
        let mut cursor = head_len.max(FIELD);

        match i {
            1 | 2 => {
                let w = WORDMARK[i - 1];
                line.push_str(&t.gradient_lit(w, sweep));
                cursor += w.chars().count();
            }
            3 => {
                line.push_str(&t.dim(SUBTITLE));
                cursor += SUBTITLE.chars().count();
            }
            5 => {
                let tag = trunc(tagline, FIELD_END - FIELD);
                line.push_str(&t.faint(&tag));
                cursor += tag.chars().count();
            }
            _ => {
                let span = FIELD_END - FIELD;
                let mut field: Vec<(usize, char)> = SEEDS
                    .iter()
                    .filter(|(row, _, _)| *row == i)
                    .map(|(_, col0, g)| {
                        (FIELD + ((*col0 - FIELD) + drift) % span, g[(drift / 2) % 3])
                    })
                    .collect();
                field.sort();
                for (col, glyph) in field {
                    if col < cursor {
                        continue;
                    }
                    line.push_str(&" ".repeat(col - cursor));
                    let far = col > FIELD + span * 2 / 3;
                    line.push_str(&if far {
                        t.fg(FAINT, 1.0)
                    } else {
                        t.fg(SLATE, glow)
                    });
                    line.push(glyph);
                    line.push_str(t.reset());
                    cursor = col + 1;
                }
            }
        }
        if cursor < FIELD_END + 2 {
            line.push_str(&" ".repeat(FIELD_END + 2 - cursor));
        }
        rows.push(line);
    }
    rows
}

fn frame_ascii(tagline: &str) -> Vec<String> {
    vec![
        "       .  *  .".into(),
        "     .  \\ | /  .        R O K H A".into(),
        "     . -- * -- .        connect to the agent net".into(),
        "     .  / | \\  .".into(),
        "       '  |  '".into(),
        format!("          |             {tagline}"),
    ]
}

/// Print the launch banner. One breath (~1s) on interactive color terminals;
/// a single still frame everywhere else.
pub fn banner(tagline: &str) {
    let t = Theme::detect();
    println!();
    if !t.unicode {
        for row in frame_ascii(tagline) {
            println!("{row}");
        }
        println!();
        return;
    }

    let animate = !t.plain() && std::env::var_os("RO_NO_ANIM").is_none();
    if !animate {
        for row in frame(&t, 0.5, usize::MAX, tagline) {
            println!("{}", row.trim_end());
        }
        println!();
        return;
    }

    const BREATH: [f32; 16] = [
        0.15, 0.3, 0.5, 0.7, 0.88, 1.0, 1.0, 0.9, 0.75, 0.6, 0.45, 0.35, 0.3, 0.38, 0.45, 0.5,
    ];
    let mut out = std::io::stdout();
    let _ = write!(out, "\x1b[?25l");
    for (i, breath) in BREATH.iter().enumerate() {
        if i > 0 {
            let _ = write!(out, "\x1b[{BANNER_ROWS}A");
        }
        let step = if i + 1 == BREATH.len() { usize::MAX } else { i };
        for row in frame(&t, *breath, step, tagline) {
            let _ = writeln!(out, "\r{row}");
        }
        let _ = out.flush();
        std::thread::sleep(std::time::Duration::from_millis(65));
    }
    let _ = write!(out, "\x1b[?25h");
    let _ = out.flush();
    println!();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain() -> Theme {
        Theme {
            mode: ColorMode::Plain,
            unicode: true,
        }
    }

    fn axis(row: &str, glyph: char) -> usize {
        row.chars().position(|c| c == glyph).unwrap()
    }

    fn col(row: &str, needle: &str) -> Option<usize> {
        row.find(needle).map(|byte| row[..byte].chars().count())
    }

    #[test]
    fn frames_hold_shape_across_the_breath() {
        for (i, b) in [0.0f32, 0.25, 0.5, 0.75, 1.0].iter().enumerate() {
            let rows = frame(&plain(), *b, i * 3, "connect to the agent net");
            assert_eq!(rows.len(), BANNER_ROWS);
            assert_eq!(axis(&rows[0], '✦'), 10, "crown off-axis at {b}");
            assert_eq!(axis(&rows[1], '|'), 10, "upper rays off-axis at {b}");
            assert_eq!(axis(&rows[2], '❁'), 10, "head off-axis at {b}");
            assert_eq!(axis(&rows[3], '|'), 10, "lower rays off-axis at {b}");
            assert_eq!(axis(&rows[4], '|'), 10, "base off-axis at {b}");
            assert_eq!(axis(&rows[5], '|'), 10, "stem off-axis at {b}");
        }
    }

    #[test]
    fn the_wordmark_and_subtitle_sit_on_one_column() {
        for b in [0.0f32, 1.0] {
            let rows = frame(&plain(), b, 4, "tag");
            assert_eq!(col(&rows[1], WORDMARK[0]), Some(FIELD));
            assert_eq!(col(&rows[2], WORDMARK[1]), Some(FIELD));
            assert_eq!(col(&rows[3], SUBTITLE), Some(FIELD));
            assert_eq!(col(&rows[5], "tag"), Some(FIELD));
        }
    }

    #[test]
    fn every_frame_has_the_same_visible_width() {
        let w = vis_len(&frame(&plain(), 0.0, 0, "x")[0]);
        for step in [0usize, 3, 7, 11, 39, usize::MAX] {
            for row in frame(&plain(), 0.6, step, "x") {
                assert_eq!(vis_len(&row), w, "ragged row at step {step}: {row:?}");
            }
        }
    }

    #[test]
    fn ascii_fallback_shares_the_axis() {
        let rows = frame_ascii("connect to the agent net");
        assert_eq!(axis(&rows[0], '*'), 10);
        assert_eq!(axis(&rows[1], '|'), 10);
        assert_eq!(axis(&rows[2], '*'), 10);
        assert_eq!(axis(&rows[3], '|'), 10);
        assert_eq!(axis(&rows[4], '|'), 10);
        assert_eq!(axis(&rows[5], '|'), 10);
        for row in rows {
            assert!(row.is_ascii(), "non-ascii in fallback: {row}");
        }
    }

    #[test]
    fn plain_mode_emits_no_escape_codes() {
        let t = plain();
        assert!(!frame(&t, 1.0, 3, "x").join("").contains('\x1b'));
        assert!(!t.ice("x").contains('\x1b'));
        assert!(!t.gradient("abc").contains('\x1b'));
        assert!(!t.prompt().contains('\x1b'));
        assert!(!t.card("t", &["a".into()]).contains('\x1b'));
    }

    #[test]
    fn cards_line_up_with_color_inside() {
        let t = Theme {
            mode: ColorMode::Truecolor,
            unicode: true,
        };
        let card = t.card("signed in", &[t.ok("✓ the Lab"), "plain line here".into()]);
        let widths: Vec<usize> = card.lines().map(vis_len).collect();
        assert!(widths.windows(2).all(|w| w[0] == w[1]), "{widths:?}");
    }

    #[test]
    fn short_and_trunc() {
        assert_eq!(
            short("XsQLRHE8cHoUjRhtjN4fcPKq2TC3SeTB57RTNRXgUXM"),
            "XsQL…gUXM"
        );
        assert_eq!(short("sage"), "sage");
        assert_eq!(trunc("abcdef", 4), "abc…");
    }
}
