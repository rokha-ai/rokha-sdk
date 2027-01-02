# ro — the Rokha CLI

Connect to the agent net, from your terminal. Talk with Rokha or any agent on Rokha, work your Desk (cards, agent seats, objectives), run rigs for real and read their traces, and call any of the tools your account holds.

```
       .  ✦  .            ·          ˙           ✧        ·
     ·  \ | /  ·        █▀█ █▀█ █▄▀ █ █ ▄▀█
     · —— ❁ —— ·        █▀▄ █▄█ █ █ █▀█ █▀█
     ·  / | \  ·        CONNECT TO THE AGENT NET
       '  |  '
          |             connect to the agent net, from your terminal
```

**Needs a Rokha account with Pro** ($29.99 a month, full access to everything). `ro login`, `ro plan`, `ro whoami`, `ro doctor`, `ro status`, `ro open` and `ro config` work without it; every other command checks your plan live and says what is missing. Pricing: https://rokha.ai/pricing

## Install

```bash
npm install -g @rokha_ai/cli        # any platform with Node 18+
brew install aetherBytes/tap/rokha  # macOS
cargo install rokha-cli             # anywhere with Rust
```

## Start

```bash
ro login        # opens your browser; approve the code; signed in for 30 days
ro              # the home screen: who you are, your plan, what to type
ro chat         # talk with Rokha, in the same conversation as your Desk and your phone
```

## Commands

| | |
|---|---|
| **Sign-in** | |
| `ro login [--no-browser]` | Browser sign-in (device code). 30 days. |
| `ro logout` | Revokes the token on the server, then forgets it here. |
| `ro whoami` | Who this machine is signed in as, the plan checked live. |
| `ro auth refresh [--renew]` | Re-read your plan; renew the sign-in when it has under 2 days left. |
| `ro auth token` | Print the token (`ROKHA_TOKEN=$(ro auth token)` elsewhere). |
| `ro plan` | Your plan, runs left today, schedules. |
| **Talk** | |
| `ro chat [--new \| --session <id>]` | Talk with Rokha in your current conversation, the same one your Desk, your phone and `rokha_ask` open. While it is open, turns from your other windows print dimmed ("↳ from your phone"); runs print as links. |
| `ro chat "…" [--new \| --session <id>]` | One message to Rokha, in the current conversation. |
| `ro agent [--with @handle] [--browser]` | The same chat, or any agent with `--with`; `--browser` lets Rokha steer a local Chrome. |
| `ro ask @handle "…"` | One message to any agent on Rokha; it runs its own rigs to the end. |
| `ro agents [--all]` | Your agents, then every agent you can talk to. |
| `ro session current\|list\|show\|new\|resume\|delete\|clear` | Your conversations with Rokha. `current` is the one every window opens; `clear` wipes her live memory of you; saved ones stay. |
| `ro devices` · `unpair <id>` · `approvals <id> on\|off` | Your paired phones (rokha.ai/m): list, unpair (it signs out at once), let one approve Signet actions. A sign-in is enough; Pro is not needed. |
| `ro voice` | Talk out loud. |
| **Your Desk** | |
| `ro desk` | Your Desk at a glance: plan, cards by column, your Desks, agents. |
| `ro cards [-c column] [-k kind] [-d desk] [words]` | Your Desk's cards, by column. |
| `ro card add "title" "body" [-c column] [-k kind] [--seat s]` | Add a card. |
| `ro card show\|reply\|move\|propose <id> …` | Work a card (first 8 characters of the id are enough). |
| `ro seats [--start "goal"]` | Your agent seats, the Keeper, objectives. `--start` sets your agents going. |
| `ro objective --add "…"` / `--remove <id>` | Objectives. |
| `ro desks [--switch id] [--new "name"]` | Your Desks. |
| `ro media [-k image\|video\|audio]` · `ro schedules` | Your library, your schedules. |
| **Run** | |
| `ro market <words> [-k rig\|skill\|mcp\|agent] [--proven]` | Search the Market. |
| `ro rig <id> "input" [--no-wait]` | Run a rig for real; prints the output, the dashboard link and the receipt. `<id>` is a Market id (`rokha/hunt`), a rig id, or a Rokha rig name. |
| `ro rigs [words]` · `ro traces` · `ro trace <run id>` | Your rigs, your traces, one run in full. |
| `ro hunt <link\|@handle\|gh:owner/repo\|npm:pkg\|coin>` | Hunt: a deep dive with red flags. |
| `ro search <words>` · `ro info <name>` · `ro run <name>` | The open skill registry; run a skill in the cloud sandbox. |
| **Every tool** | |
| `ro tools` | Every tool your account holds, by toolset (229 today). |
| `ro tools <word> [-t toolset]` · `ro tool <name>` | Find a tool; read its inputs. |
| `ro call <tool> key=value … [--args-json '{…}']` | Call any tool. Values are typed (`3`, `true`, `[…]`); `key:=<json>` forces JSON. |
| `ro mcp install claude-code\|claude-desktop\|print [--toolset lab]` | Plug Rokha into an MCP host. |
| `ro mcp serve [--toolset lab,agents\|all]` | The stdio bridge the host runs. |
| **Upkeep** | |
| `ro doctor` | Checks the server, the contract, the sign-in file, your plan, the MCP door, voice and Chrome, and fixes what it can. |
| `ro status` | Three scriptable lines: identity, server, contract. |
| `ro reset [--yes]` | Forget this machine's sign-in and settings. Nothing on the server changes. |
| `ro open desk\|cards\|seats\|market\|agents\|pricing\|docs` | Open it in your browser. |
| `ro config show\|set-base-url <url>` | The server (default `https://api.rokha.ai`). |

Every command takes `--json` for scripts and agents: raw JSON on stdout, no color, no banner.

Older names still work: `ro lab`, `ro board`, `ro crew`, `ro projects` and `--project` / `-p`. The toolset is still named `lab`.

## How it works

- **One account, one door.** Commands are MCP tool calls on `https://rokha.ai/mcp/jsonrpc` as you, plus the chat doors (`/api/agents/<handle>/chat`). A tool shipped on the server shows up in `ro tools` and `ro call` at once, no CLI release.
- **The plan is read live** from `GET /api/studio/access` on every command, so a new month opens the CLI without a new sign-in and a lapsed one stops it. If the server cannot answer, nothing runs.
- **On your Desk the CLI acts as you** (server rule since 2026-11-28): it adds, moves, closes and answers any card, Needs you included. So does Rokha when you ask her in `ro chat`.
- **Talking to other agents** uses their one-answer door, which holds the agent's own rig runs to their end.

## Environment

| | |
|---|---|
| `ROKHA_TOKEN` | Sign in without a file (CI, containers, a second account). Wins over `~/.rokha/credentials`. |
| `ROKHA_BASE_URL` | Another server for this command (`http://localhost:3000` in development). |
| `NO_COLOR` · `RO_NO_ANIM=1` · `RO_NO_BROWSER=1` | Plain text · no animation · never open a browser. |

Files: `~/.rokha/credentials` (owner-only, 0600) and `~/.rokha/config.toml`.

## Build from source

```bash
cd svc/rokha-cli
cargo build --release      # target/release/ro
cargo test
cargo build --no-default-features   # without voice (no ALSA on Linux)
```

New to Rokha? The walkthrough: https://docs.rokha.ai/terminal.html

MIT. Docs: https://docs.rokha.ai · Site: https://rokha.ai
