# AGENTS.md

For any coding agent working in this repository (Claude Code, Codex, or another).

This is Rokha's public client repository: the `ro` CLI (`svc/rokha-cli`), the SDKs (`sdk/`), the wire contract (`schemas/openapi.yaml`), the public skills (`skills/`) and the docs site (`docs/`, served at docs.rokha.ai).

1. **`main` is the docs deploy.** A merge to `main` publishes docs.rokha.ai. Work rides a branch; merging or pushing `main` needs the maintainer's word for that change.
2. **A contract change moves together.** `schemas/openapi.yaml`, both SDKs and `CHANGELOG.md` change in one pull request. A breaking change is called out in the changelog.
3. **Say only what is live.** Docs and tool descriptions describe what the platform does today. No placeholder examples that would not run.
4. **Nothing private goes in.** No keys, tokens, wallet files, session files or operational data. This repository is public.
5. **The platform is a separate repository.** Its `schemas/` and `skills/` are copies of these, so a change here is made first and copied there after. If you have that checkout beside this one, read its `AGENTS.md` first: it holds the current goals and the work list.

Build the CLI with `cargo build` in `svc/rokha-cli`. `GEMINI.md` is the guide for an agent that is using Rokha through the MCP server, not for one changing this repository.
