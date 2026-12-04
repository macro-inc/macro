---
pr: 6965
title: "fix(ai): AI document edits are presented under the initiating agent's name"
date: 2026-09-27
area: "ai"
crates:
  - "agent_harness_service"
  - "agent_inmem"
  - "ai-editing-worker"
  - "ai_tools"
  - "documents"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/ai-editing-worker/client.ts"
  - "crates/agent_inmem/Cargo.toml"
  - "crates/agent_inmem/src/domain/engine.rs"
  - "crates/agent_inmem/src/outbound/manager/test.rs"
  - "crates/agent_inmem/src/outbound/rig_engine/test.rs"
  - "crates/agent_inmem/src/rig_engine.rs"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/documents/src/domain/ports/editing.rs"
  - "crates/documents/src/inbound/toolset.rs"
  - "crates/documents/src/inbound/toolset/edit_document.rs"
  - "crates/documents/src/inbound/toolset/edit_document/test.rs"
  - "crates/documents/src/outbound/editing_worker_client.rs"
  - "docs/AGENT_GUIDE/documents.md"
  - "services/agent_harness_service/src/containers.rs"
  - "services/ai-editing-worker/AI_EDITING.md"
  - "services/ai-editing-worker/src/ai-editing/awareness/awareness-source.test.ts"
  - "services/ai-editing-worker/src/ai-editing/awareness/awareness-source.ts"
  - "services/ai-editing-worker/src/ai-editing/awareness/peer-pool.test.ts"
  - "services/ai-editing-worker/src/ai-editing/awareness/peer-pool.ts"
  - "services/ai-editing-worker/src/endpoints/edit.ts"
  - "services/ai-editing-worker/src/run-edit.ts"
  - "tooling/xtask/crates/xtask_local/src/local/local_env.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env/test.rs"
severity: user-facing
source: backfilled
---

# fix(ai): AI document edits are presented under the initiating agent's name

[#6965](https://github.com/macro-inc/macro/pull/6965), merged 2026-09-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When an AI edits a document, the live cursor readers see was labelled with a name from a fixed pool (`Wolf (AI)`, `Teo (AI)`, ...) that had nothing to do with who asked for the edit. Edits now inherit the name of the agent / persona that initiated them: `Macro (AI)` for Macro's own edits (chat, channel bot, MCP, inline "Edit with AI"), and `<agent> (AI)` for an in-process agent session's bot (e.g. `Grunk (AI)` for a custom agent).

## How it was found

_not recorded_

## Prevention

- `services/ai-editing-worker`: `vitest run` — 403 tests pass, incl. new `PeerPool.forEditor` / `aiLabel` tests and one that decodes the broadcast awareness bytes and asserts two concurrent writers both read `Macro (AI)`.
- `cargo test -p documents --lib inbound::toolset` — 44 pass, incl. new tests: default actor presents as `Macro`, `with_actor(TEST_A).with_actor_name("Grunk")` presents as `Grunk` with the token actor `TEST_A`, an unnamed custom bot presents no editor, blank names are no name.
- `cargo test -p agent_inmem --lib` — 70 pass. `cargo test -p xtask_local --features local-stack local_env` — 19 pass. `cargo check --tests` for `agent_harness_service`, `ai_tools`, `documents` clean. `tsc` for the worker and `apps/web` clean. `just check` passes.
- Browser (local Cursor Cloud stack, Nix-built binaries from this branch): inline **Edit with AI** streams text under a `Macro (AI)` cursor tag; a custom chat agent **Grunk** (in-memory harness) asked to `EditDocument` streams its paragraph under a `Grunk (AI)` tag.

[Inline AI edit: cursor tag reads Macro (AI)](https://cursor.com/agents/bc-ed1c870b-68f9-4ff7-a6c4-effda0f01c0d/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fscreenshot_ai_edit_cursor_tag_macro_ai.webp)
[Custom agent Grunk editing: cursor tag reads Grunk (AI)](https://cursor.com/agents/bc-ed1c870b-68f9-4ff7-a6c4-effda0f01c0d/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fscreenshot_grunk_agent_edit_cursor_tag_grunk_ai.png)

## Prior art

_not recorded_
