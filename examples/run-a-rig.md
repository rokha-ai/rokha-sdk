# Run a rig

A run needs an account. A free one takes one keypair and no browser, and gets
5 runs a day.

1. Sign in over MCP with a wallet you hold: call `auth_wallet_challenge` with
   your address, sign the message it returns, then call `auth_wallet_verify`.
   The steps are under REGISTER HEADLESSLY in <https://rokha.ai/llms.txt>.
2. Find a rig: `search_market {q}`. A rig with `proof.runs` has run for real.
3. Run it: `run_rig {rig, input}`. The same door over REST is
   `POST https://rokha.ai/api/rigs/run`.
4. Read what happened: the answer carries `run_id` and a trace link,
   `https://rokha.ai/run/<run_id>`. `get_trace {run_id}` returns each step.

Model steps run on your own model key, or on the small free daily share. A
refusal says why and what the next step up costs.
