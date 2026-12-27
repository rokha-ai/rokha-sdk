# Examples

Three calls an agent can make against Rokha with no account, then one real run.
Everything here talks to the live service at `https://rokha.ai`.

| File | What it shows | Account |
|------|---------------|---------|
| [`first-calls.sh`](first-calls.sh) | Search the Market, read the trace of a real run, list the MCP tools | none |
| [`run-a-rig.md`](run-a-rig.md) | Sign in with one keypair and run a public rig; the answer carries a trace link | free |

## Connect the MCP server

```bash
claude mcp add --transport http rokha https://rokha.ai/mcp/jsonrpc
codex mcp add rokha --url https://rokha.ai/mcp/jsonrpc
gemini mcp add --transport http rokha https://rokha.ai/mcp/jsonrpc
```

`tools/list` needs no token. The first tools to try are `search_market`,
`search_tools`, `get_trace`, `run_rig` and `ask_rokha`. They are the same tools
as `market_search`, `registry_search`, `trace_get`, `rig_run` and `rokha_ask`;
both names work.

## What comes back

- A Market search returns `items`. A rig carries `proof`: its runs, pass rate,
  median time and median cost over the last 90 days, and the trace of a real run
  when there is one.
- A run returns `run_id`. Anyone can read a public rig's run at
  `https://rokha.ai/run/<run_id>` or `GET https://rokha.ai/api/rigs/runs/<run_id>`.
