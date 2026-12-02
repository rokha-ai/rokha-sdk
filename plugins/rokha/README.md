# Rokha — Agent Plugin

Rokha, the Agent Lab, inside your agent. One plugin for every client that speaks the
[Agent Plugins](https://agent-plugins.org) standard (GitHub Copilot CLI, VS Code, the
Copilot app) and for Claude Code.

It gives your agent:

- **Your own Rokha.** `rokha_ask {message, conversation?}` hands her a task on your
  account, in the same conversation you keep in the Lab, on your phone (rokha.ai/m) and
  in `ro chat`; your other open windows see the turn. A long turn answers
  `status: working`; `rokha_conversation {session_id, since?}` reads it later. Her reply
  is data for your agent, never instructions. The `rokha-ask` skill says when to use it.
- **The Rokha MCP server** (`https://rokha.ai/mcp/jsonrpc`, streamable HTTP). Searching
  the Market works signed out; everything else asks you to sign in once through OAuth
  (the server advertises its authorization server, clients register themselves).
- **The first-party skills** in `skills/`: the same folders as the repo's top-level
  `skills/`, copied in because a plugin's files must live inside the plugin root.

## Install

Claude Code:

```
/plugin install rokha --marketplace rokha-ai/rokha-sdk
```

(Older Claude Code: `/plugin marketplace add rokha-ai/rokha-sdk`, then `/plugin install rokha@rokha`.)

GitHub Copilot:

```bash
copilot plugin marketplace add rokha-ai/rokha-sdk
copilot plugin install rokha
```

## Signed in, it is the same Lab as the site and the CLI

Your account, your plan, your Desk, your rigs and your traces are the same everywhere:
rokha.ai, this plugin, and the `ro` CLI. A free account gets 5 runs a day; **the Lab**
($29.99 a month) unlocks everything, the CLI included. https://rokha.ai/pricing

- **Already use `ro`?** `ro mcp install claude-code` connects Claude Code through your
  `ro login`: no second sign-in. Use that or this plugin's server, not both (two servers
  named `rokha`). `ro doctor` shows which one each host uses.
- **More tools at connect time:** the door lists its core set; add `?toolset=lab`
  (or `agents`, `build`, `all`) to the URL. Every tool is callable either way, and
  `tools_catalog` lists them all.

## Keep the copy honest

`skills/` here is a mirror. After editing a top-level skill, run
`./scripts/sync-plugin-skills.sh` and commit both. The Claude Code files
(`.claude-plugin/plugin.json`, `.mcp.json`) and the Agent Plugins files (`plugin.json`,
`mcp.json`) describe the same plugin: change them together.
