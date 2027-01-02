mod api_client;
#[cfg(feature = "voice")]
mod audio;
mod browser;
mod cli;
mod config;
mod credentials;
mod gate;
mod live;
mod mcp;
mod render;
mod stream;
mod theme;
mod tui;

use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "ro",
    bin_name = "ro",
    version,
    about = "Rokha: connect to the agent net, from your terminal",
    long_about = "Rokha: connect to the agent net, from your terminal.\n\nTalk with Rokha or any agent, work your Desk (cards, agent seats, objectives), run rigs for real and call any of your tools. Needs a signed-in account with Pro: `ro login`, then `ro`.",
    after_help = "Run `ro` alone for the home screen. Every command takes --json for scripts.\nSign in once with `ro login`, or set ROKHA_TOKEN. Server: `ro config set-base-url`."
)]
struct Cli {
    /// Machine output: raw JSON, no decoration
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
pub enum ComputerAction {
    /// Whether it is awake, its size and your minutes
    Status,
    /// Wake it (your files are put back)
    Start,
    /// Put it to sleep (your home folder is saved)
    Stop,
    /// Run one command in the home folder
    Run {
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        command: Vec<String>,
    },
    /// Run one command in the shared shell: a `cd` carries to the next
    Sh {
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        command: Vec<String>,
    },
    /// The last commands and who ran each
    Activity,
}

#[derive(Subcommand)]
enum Commands {
    // ── sign-in ──────────────────────────────────────────────────────────
    /// Sign in through your browser (30 days)
    #[command(display_order = 1)]
    Login {
        /// Print the link instead of opening a browser
        #[arg(long)]
        no_browser: bool,
    },
    /// Sign out: revoke the token on the server and forget it here
    #[command(display_order = 2)]
    Logout,
    /// Who this machine is signed in as (checked live)
    #[command(display_order = 3)]
    Whoami,
    /// Sign-in upkeep: refresh, token
    #[command(display_order = 4)]
    Auth {
        #[command(subcommand)]
        action: AuthAction,
    },
    /// Your plan and what is left today
    #[command(display_order = 5)]
    Plan,

    // ── talk ─────────────────────────────────────────────────────────────
    /// Talk with Rokha, or any agent with --with (streamed; Rokha's are saved)
    #[command(display_order = 10)]
    Agent {
        /// Talk to another agent by handle (e.g. @openindex)
        #[arg(long, short)]
        with: Option<String>,
        /// Also drive a local Chrome at rokha.ai that Rokha can steer
        #[arg(long)]
        browser: bool,
        /// Start a new conversation instead of carrying on the current one
        #[arg(long, conflicts_with = "session")]
        new: bool,
        /// Carry on this conversation
        #[arg(long)]
        session: Option<String>,
    },
    /// Talk with Rokha in your current conversation, the same one as the Desk
    /// and your phone. With no message it stays open and shows turns from
    /// your other windows.
    #[command(display_order = 11)]
    Chat {
        /// One message (leave out to keep the chat open)
        #[arg(num_args = 0..)]
        message: Vec<String>,
        /// Start a new conversation (it becomes the current one)
        #[arg(long, conflicts_with = "session")]
        new: bool,
        /// Carry on this conversation (ro session list shows them)
        #[arg(long)]
        session: Option<String>,
    },
    /// One message to any agent on Rokha: ro ask @handle "…"
    #[command(display_order = 12)]
    Ask {
        handle: String,
        #[arg(required = true, num_args = 1..)]
        message: Vec<String>,
    },
    /// Your agents, and every agent you can talk to
    #[command(display_order = 13)]
    Agents {
        /// List every public agent, not the first few
        #[arg(long)]
        all: bool,
    },
    /// Conversations with Rokha: list, show, new, resume, delete, clear
    #[command(display_order = 14)]
    Session {
        #[command(subcommand)]
        action: SessionAction,
    },
    /// Your paired phones: list, unpair, approvals on|off
    #[command(display_order = 16)]
    Devices {
        #[command(subcommand)]
        action: Option<DevicesAction>,
    },
    /// Talk to Rokha out loud
    #[command(display_order = 15)]
    Voice {
        #[arg(long)]
        browser: bool,
    },

    /// Start a Desk: one agent, one skill loop, your first card (free)
    #[command(display_order = 1)]
    Start {
        /// The kind of Desk to start: build, research or growth
        #[arg(long)]
        desk: Option<String>,
        /// The first thing you want done, in a sentence
        #[arg(long)]
        first: Option<String>,
        /// Do not offer to bring this folder's AGENTS.md, skills or MCP config
        #[arg(long)]
        no_context: bool,
    },
    // ── the desk ─────────────────────────────────────────────────────────
    /// Your Desk at a glance
    #[command(name = "desk", alias = "lab", display_order = 20)]
    Lab,
    /// Your Desk's cards, by column
    #[command(name = "cards", alias = "board", display_order = 21)]
    Board {
        /// Only this column (inbox, needs_you, researching, …, done)
        #[arg(long, short)]
        column: Option<String>,
        /// Only this kind (finding, build, content, support, …)
        #[arg(long, short)]
        kind: Option<String>,
        /// Which Desk (id or name)
        #[arg(
            long = "desk",
            short = 'd',
            alias = "project",
            short_alias = 'p',
            value_name = "DESK"
        )]
        project: Option<String>,
        /// Words to find in a card
        query: Option<String>,
    },
    /// One card: add, show, move, reply
    #[command(display_order = 22)]
    Card {
        #[command(subcommand)]
        action: CardCmd,
        /// Which Desk (id or name)
        #[arg(
            long = "desk",
            short = 'd',
            alias = "project",
            short_alias = 'p',
            value_name = "DESK",
            global = true
        )]
        project: Option<String>,
    },
    /// Your agent seats, the Keeper and objectives (--start "goal" sets them going)
    #[command(name = "seats", alias = "crew", display_order = 23)]
    Crew {
        #[arg(long)]
        start: Option<String>,
        /// Which Desk (id or name)
        #[arg(
            long = "desk",
            short = 'd',
            alias = "project",
            short_alias = 'p',
            value_name = "DESK"
        )]
        project: Option<String>,
    },
    /// Add or remove an objective
    #[command(display_order = 24)]
    Objective {
        #[arg(long)]
        add: Option<String>,
        #[arg(long)]
        remove: Option<String>,
        /// Which Desk (id or name)
        #[arg(
            long = "desk",
            short = 'd',
            alias = "project",
            short_alias = 'p',
            value_name = "DESK"
        )]
        project: Option<String>,
    },
    /// Your Desks (--switch <id>, --new "name")
    #[command(name = "desks", alias = "projects", display_order = 25)]
    Projects {
        #[arg(long)]
        switch: Option<String>,
        #[arg(long)]
        new: Option<String>,
    },
    /// Your media library
    #[command(display_order = 26)]
    Media {
        #[arg(long, short)]
        kind: Option<String>,
    },
    /// Your schedules
    #[command(display_order = 27)]
    Schedules,
    /// Your Desk's cloud computer: ro computer [start|stop|activity], or
    /// ro computer run <command> (sh keeps the folder you cd into)
    #[command(display_order = 28)]
    Computer {
        #[command(subcommand)]
        action: Option<ComputerAction>,
    },

    // ── run ──────────────────────────────────────────────────────────────
    /// Search the Market: rigs, skills, MCP servers, agents
    #[command(display_order = 30)]
    Market {
        query: Vec<String>,
        /// rig | skill | mcp | agent | builder
        #[arg(long, short)]
        kind: Option<String>,
        #[arg(long)]
        proven: bool,
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    /// Run a rig for real and show the output: ro rig rokha/hunt "a link"
    #[command(display_order = 31)]
    Rig {
        /// A Market id (provider/name), a rig id, or a Rokha rig name
        id: String,
        input: Vec<String>,
        /// Start it and return at once
        #[arg(long)]
        no_wait: bool,
    },
    /// The rigs you own
    #[command(display_order = 32)]
    Rigs { query: Option<String> },
    /// Your traces, newest first
    #[command(display_order = 33)]
    Traces {
        #[arg(long, default_value_t = 20)]
        limit: u32,
        #[arg(long)]
        rig: Option<String>,
    },
    /// One run or trace in full
    #[command(display_order = 34)]
    Trace { id: String },
    /// Hunt: a deep dive on a link, @handle, repo, package or coin
    #[command(display_order = 35)]
    Hunt {
        #[arg(required = true, num_args = 1..)]
        target: Vec<String>,
    },
    /// Run an open-registry skill in the cloud sandbox
    #[command(display_order = 36)]
    Run {
        slug: String,
        #[arg(long)]
        provider: Option<String>,
        #[arg(long, short)]
        instruction: Option<String>,
        /// key=value (repeatable)
        #[arg(long = "param", short)]
        param: Vec<String>,
    },
    /// Search the open skill registry
    #[command(display_order = 37)]
    Search {
        #[arg(num_args = 0..)]
        query: Vec<String>,
    },
    /// One registry listing in detail
    #[command(display_order = 38)]
    Info { name: String },

    // ── every tool ───────────────────────────────────────────────────────
    /// Every tool your account holds (by toolset, or find one)
    #[command(display_order = 40)]
    Tools {
        /// A word to find in a tool's name or description (`list` / `info` keep
        /// the 1.0 registry forms working: `ro tools list <q>` = `ro search`)
        #[arg(num_args = 0..)]
        filter: Vec<String>,
        /// core | build | agents | sell | lab | signet | tasks | about | all
        #[arg(long, short)]
        toolset: Option<String>,
    },
    /// What one tool does and the inputs it takes
    #[command(display_order = 41)]
    Tool { name: String },
    /// Call any tool: ro call board_cards column=inbox
    #[command(display_order = 42)]
    Call {
        tool: String,
        /// key=value (typed: numbers, true/false, JSON); key:=raw JSON
        args: Vec<String>,
        /// All arguments as one JSON object
        #[arg(long)]
        args_json: Option<String>,
    },
    /// The MCP bridge: serve, install into Claude Code / Desktop
    #[command(display_order = 43)]
    Mcp {
        #[command(subcommand)]
        action: McpAction,
    },

    // ── upkeep ───────────────────────────────────────────────────────────
    /// Check everything (server, sign-in, plan, MCP, voice) and fix what it can
    #[command(display_order = 50)]
    Doctor,
    /// Server reachable, signed in, contract match (scriptable)
    #[command(display_order = 51, alias = "health")]
    Status,
    /// Forget this machine's sign-in and settings
    #[command(display_order = 52)]
    Reset {
        #[arg(long, short)]
        yes: bool,
    },
    /// Open rokha.ai in your browser: desk, cards, seats, market, agents, pricing, docs
    #[command(display_order = 53)]
    Open {
        #[arg(default_value = "desk")]
        target: String,
    },
    /// Show or set the server address
    #[command(display_order = 54)]
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// A full-screen dashboard
    #[command(display_order = 55)]
    Tui,
    /// Open rokha.ai in a Chrome that Rokha can steer
    #[command(display_order = 56)]
    Browser {
        #[arg(default_value = "https://rokha.ai")]
        url: String,
    },
    /// Print the CLI + contract version
    #[command(display_order = 57)]
    Version,
}

#[derive(Subcommand)]
enum AuthAction {
    /// Re-read your plan; renew the sign-in when it is close to expiring
    Refresh {
        /// Renew now (trades the token for a 24-hour one)
        #[arg(long)]
        renew: bool,
    },
    /// Print the token (for ROKHA_TOKEN elsewhere)
    Token,
    /// Same as `ro whoami`
    Status,
}

#[derive(Subcommand)]
enum DevicesAction {
    /// Every phone paired with your account (the default)
    List,
    /// Unpair a phone: its sessions end at once
    Unpair { id: String },
    /// Let a phone approve Signet actions, or stop it: approvals <id> on|off
    Approvals {
        id: String,
        #[arg(value_parser = ["on", "off"])]
        state: String,
    },
}

#[derive(Subcommand)]
enum SessionAction {
    /// The conversation every window opens (the most recent)
    Current,
    /// Saved conversations, newest first
    List,
    /// Read one back
    Show { id: String },
    /// Fresh start: clear her live memory and open a new saved session
    New,
    /// Carry an old conversation on
    Resume { id: String },
    /// Remove one
    Delete { id: String },
    /// Clear Rokha's live memory of you (saved sessions stay)
    Clear,
}

#[derive(Subcommand)]
enum CardCmd {
    /// Add a card: ro card add "title" "what it is"
    Add {
        title: String,
        body: String,
        #[arg(long, short)]
        column: Option<String>,
        #[arg(long, short)]
        kind: Option<String>,
        /// Hand it to an agent seat
        #[arg(long)]
        seat: Option<String>,
    },
    /// Read a card and its replies
    Show { id: String },
    /// Move a card, with the reason: ro card move <id> testing "built it"
    Move {
        id: String,
        column: String,
        reason: Vec<String>,
    },
    /// Propose a move for Rokha or you to decide (e.g. done)
    Propose {
        id: String,
        column: String,
        reason: Vec<String>,
    },
    /// Reply on a card
    Reply {
        id: String,
        #[arg(required = true, num_args = 1..)]
        text: Vec<String>,
    },
}

#[derive(Subcommand)]
enum McpAction {
    /// Serve the platform's tools over stdio as you
    Serve {
        /// List more at connect time: lab, agents, build, … or all
        #[arg(long)]
        toolset: Option<String>,
    },
    /// Add the bridge to a host: claude-code | claude-desktop | print
    Install {
        #[arg(default_value = "print")]
        host: String,
        #[arg(long)]
        toolset: Option<String>,
    },
}

#[derive(Subcommand)]
enum ConfigAction {
    /// Print the config
    Show,
    /// Set the server address (default https://api.rokha.ai)
    SetBaseUrl { url: String },
}

#[tokio::main]
async fn main() {
    let matches = Cli::command()
        .styles(theme::clap_styles())
        .before_help(theme::help_header())
        .get_matches();
    let cli = match Cli::from_arg_matches(&matches) {
        Ok(c) => c,
        Err(e) => e.exit(),
    };
    render::set_json(cli.json);
    let cfg = config::Config::load();
    let client = api_client::RokhaClient::new(&cfg.erebus_url);
    let base = client.base_url().to_string();
    let base = base.as_str();

    let Some(command) = cli.command else {
        std::process::exit(cli::home::home(base).await);
    };

    let code: i32 = match command {
        Commands::Login { no_browser } => cli::auth::login(base, no_browser).await,
        Commands::Logout => cli::auth::logout(base).await,
        Commands::Whoami => cli::auth::whoami(base).await,
        Commands::Auth { action } => match action {
            AuthAction::Refresh { renew } => cli::auth::refresh(base, renew).await,
            AuthAction::Token => cli::auth::token(),
            AuthAction::Status => cli::auth::whoami(base).await,
        },
        Commands::Plan => cli::home::plan(base).await,

        Commands::Agent {
            with,
            browser,
            new,
            session,
        } => {
            let conv = cli::session::Conversation::from_flags(new, session);
            cli::agent::repl(&client, browser, with, conv, "ro agent").await
        }
        Commands::Chat {
            message,
            new,
            session,
        } => {
            let conv = cli::session::Conversation::from_flags(new, session);
            if message.is_empty() {
                cli::agent::repl(&client, false, None, conv, "ro chat").await
            } else {
                cli::agents::chat(base, "rokha", &message.join(" "), conv).await
            }
        }
        Commands::Ask { handle, message } => {
            cli::agents::chat(
                base,
                &handle,
                &message.join(" "),
                cli::session::Conversation::Current,
            )
            .await
        }
        Commands::Devices { action } => match action.unwrap_or(DevicesAction::List) {
            DevicesAction::List => cli::devices::list(base).await,
            DevicesAction::Unpair { id } => cli::devices::unpair(base, &id).await,
            DevicesAction::Approvals { id, state } => {
                cli::devices::approvals(base, &id, state == "on").await
            }
        },
        Commands::Agents { all } => cli::agents::list(base, all).await,
        Commands::Session { action } => {
            use cli::session::Action;
            let a = match action {
                SessionAction::Current => Action::Current,
                SessionAction::List => Action::List,
                SessionAction::Show { id } => Action::Show(id),
                SessionAction::New => Action::New,
                SessionAction::Resume { id } => Action::Resume(id),
                SessionAction::Delete { id } => Action::Delete(id),
                SessionAction::Clear => Action::Clear,
            };
            cli::session::run(base, a).await
        }
        Commands::Voice { browser } => {
            #[cfg(feature = "voice")]
            {
                cli::voice::convo(&client, browser).await
            }
            #[cfg(not(feature = "voice"))]
            {
                let _ = browser;
                eprintln!("This build has no voice. Reinstall with default features (on Linux, libasound2).");
                1
            }
        }

        Commands::Start {
            desk,
            first,
            no_context,
        } => cli::start::start(base, desk, first, no_context).await,
        Commands::Lab => cli::lab::digest(base).await,
        Commands::Board {
            column,
            kind,
            project,
            query,
        } => cli::lab::board(base, column, kind, project, query).await,
        Commands::Card { action, project } => {
            use cli::lab::CardAction;
            let a = match action {
                CardCmd::Add {
                    title,
                    body,
                    column,
                    kind,
                    seat,
                } => CardAction::Add {
                    title,
                    body,
                    column,
                    kind,
                    seat,
                },
                CardCmd::Show { id } => CardAction::Show { id },
                CardCmd::Move { id, column, reason } => {
                    let reason = reason.join(" ");
                    CardAction::Move {
                        id,
                        column,
                        reason: if reason.is_empty() {
                            "moved from the terminal".into()
                        } else {
                            reason
                        },
                    }
                }
                CardCmd::Propose { id, column, reason } => CardAction::Propose {
                    id,
                    column,
                    reason: reason.join(" "),
                },
                CardCmd::Reply { id, text } => CardAction::Reply {
                    id,
                    text: text.join(" "),
                },
            };
            cli::lab::card(base, a, project).await
        }
        Commands::Crew { start, project } => cli::lab::crew(base, project, start).await,
        Commands::Objective {
            add,
            remove,
            project,
        } => cli::lab::objective(base, add, remove, project).await,
        Commands::Projects { switch, new } => cli::lab::projects(base, switch, new).await,
        Commands::Media { kind } => cli::lab::media(base, kind).await,
        Commands::Schedules => cli::lab::schedules(base).await,
        Commands::Computer { action } => cli::lab::computer(base, action).await,

        Commands::Market {
            query,
            kind,
            proven,
            limit,
        } => cli::work::market(base, query, kind, proven, limit).await,
        Commands::Rig { id, input, no_wait } => cli::work::rig_run(base, &id, input, no_wait).await,
        Commands::Rigs { query } => cli::work::rigs(base, query).await,
        Commands::Traces { limit, rig } => cli::work::traces(base, limit, rig).await,
        Commands::Trace { id } => cli::work::trace(base, &id).await,
        Commands::Hunt { target } => cli::work::hunt(base, target).await,
        Commands::Run {
            slug,
            provider,
            instruction,
            param,
        } => {
            cli::run::run(
                &client,
                &slug,
                provider.as_deref(),
                instruction.as_deref(),
                &param,
            )
            .await
        }
        Commands::Search { query } => cli::tools::search(&client, &query.join(" ")).await,
        Commands::Info { name } => cli::tools::info(&client, &name).await,

        Commands::Tools { filter, toolset } => match filter.split_first() {
            // 1.0 compatibility: the registry forms moved to `ro search` / `ro info`.
            Some((first, rest)) if first == "list" => {
                cli::tools::search(&client, &rest.join(" ")).await
            }
            Some((first, rest)) if first == "info" && !rest.is_empty() => {
                cli::tools::info(&client, &rest.join(" ")).await
            }
            _ => {
                let f = filter.join(" ");
                cli::tools::catalog(base, if f.is_empty() { None } else { Some(f) }, toolset).await
            }
        },
        Commands::Tool { name } => cli::tools::describe(base, &name).await,
        Commands::Call {
            tool,
            args,
            args_json,
        } => cli::tools::call(base, &tool, &args, args_json).await,
        Commands::Mcp { action } => match action {
            McpAction::Serve { toolset } => mcp::server::serve(base, toolset).await,
            McpAction::Install { host, toolset } => {
                mcp::install::install(&host, toolset.as_deref())
            }
        },

        Commands::Doctor => cli::home::doctor(base).await,
        Commands::Status => cli::status::run(&client).await,
        Commands::Reset { yes } => cli::home::reset(yes),
        Commands::Open { target } => cli::home::open(base, &target),
        Commands::Config { action } => match action {
            ConfigAction::Show => cli::config_cmd::show(&cfg),
            ConfigAction::SetBaseUrl { url } => cli::config_cmd::set_base_url(&url),
        },
        Commands::Tui => match gate::require_lab(base, "ro tui").await {
            Ok(_) => {
                tui::dashboard::run(&client).await;
                0
            }
            Err(c) => c,
        },
        Commands::Browser { url } => match browser::Browser::launch_or_attach(&url).await {
            Ok(mut b) => {
                if let Err(e) = b.navigate(&url).await {
                    eprintln!("ro browser: navigate failed: {e}");
                }
                let t = theme::Theme::detect();
                println!("{} {url} is open and Rokha can steer it.", t.check());
                println!("  {}", t.dim("ro agent --browser to talk while she drives"));
                0
            }
            Err(e) => {
                eprintln!("ro browser: {e}");
                1
            }
        },
        Commands::Version => {
            cli::status::version().await;
            0
        }
    };
    if code != 0 {
        std::process::exit(code);
    }
}
