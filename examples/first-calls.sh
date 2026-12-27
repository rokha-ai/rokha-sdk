#!/usr/bin/env bash
# Three calls with no account: find a tool, check its proof, list the MCP tools.
set -euo pipefail
BASE="${ROKHA_BASE:-https://rokha.ai}"
RUN_ID="${1:-7994eb21-d963-4df9-bfc7-52a8cfc4f90f}"

echo "1. Search the Market for rigs that post to X"
curl -fsS "$BASE/api/market?kind=rig&q=x-post-natural" |
  jq '.items[:3][] | {id, kind, runs: .proof.runs, pass_rate: .proof.pass_rate}'

echo "2. Read the trace of one real run of a public rig"
curl -fsS "$BASE/api/rigs/runs/$RUN_ID" |
  jq '{status, steps: (.steps | length), run: ("https://rokha.ai/run/" + .run_id)}'

echo "3. List the MCP tools (no token needed)"
curl -fsS -X POST "$BASE/mcp/jsonrpc" -H 'content-type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' |
  jq '[.result.tools[].name] | {count: length, first: .[:8]}'
