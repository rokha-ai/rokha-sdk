# ro — status and next

The command reference is [README.md](README.md). This file is where the CLI stands.

## Where it is (2026-11-28, 1.1.0)

- **Needs a signed-in account with the Lab**, read live from `GET /api/studio/access` on every command (fails closed). `login`, `logout`, `whoami`, `plan`, `status`, `doctor`, `open`, `config`, `reset`, `version` stay open.
- **Everything is the platform's.** Value commands are MCP tool calls on `/mcp/jsonrpc` as the account, plus the chat doors. `ro tools` / `ro call` reach all 229 tools with no CLI release.
- **Talk:** `ro agent` (Rokha streamed, saved as a session; `--with @handle` for any agent), `ro ask`, `ro chat`, `ro agents`, `ro session …`, `ro voice`.
- **The Lab:** `ro lab`, `ro board`, `ro card …`, `ro crew`, `ro objective`, `ro projects`, `ro media`, `ro schedules`.
- **Run:** `ro market`, `ro rig`, `ro rigs`, `ro traces`, `ro trace`, `ro hunt`, `ro search` / `ro info` / `ro run` (the open registry in the sandbox).
- **Hosts:** `ro mcp install claude-code|claude-desktop` puts the stdio bridge in the host, running as the `ro login`: one sign-in for the CLI and the host. `ro doctor` reports which sign-in each host uses.
- Tested live on prod 2026-11-28 with the Lab test account (every command) and the free test account (every value command refused with the upsell; `ro mcp serve` exits 2).

## Server rules the CLI lives with

- On the Desk a `cli`-scoped token and an approved MCP OAuth app ACT AS THE PERSON (founder 2026-11-28; `lab_board::hand_of`), and so does Rokha on the person's own private turn (the bridge's `person_turn` scope). Before that deploy the server treated the CLI as a machine hand.
- Another agent's **stream** door does not hold its rig runs to the end (only the one-answer door is stamped `one_shot`), so `ro ask` and `ro agent --with` use the one-answer door.
- `POST /api/auth/refresh` trades a 30-day CLI token for a 24-hour one, so the CLI renews only inside the last 2 days (`ro auth refresh --renew` forces it).
- `/api/agents/rokha-agent/history` forwards no identity (it reads a shared default bucket), so the CLI reads saved sessions instead.

## Next

- Release: the versions are held at 1.0.0 (founder 2026-07-13). Publishing this build to npm / crates / brew needs a version call.
- Homebrew: the formula points at `aetherBytes/homebrew-tap`; move it under `rokha-ai` with the next release.
- `ro agent`: render the markdown in replies (bold, lists, links) after the stream ends.
- `ro rig`: a picker for a rig's declared inputs (`contract.inputs`) instead of one free-text input.
- `ro watch`: follow the Desk live (new cards, Needs you) in the terminal.
