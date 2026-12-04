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
source: enriched
---

# fix(ai): AI document edits are presented under the initiating agent's name

[#6965](https://github.com/macro-inc/macro/pull/6965), merged 2026-09-27.

## Symptom

An AI editing cursor could show a name unrelated to the agent that initiated the edit.

## Root cause

The editing worker borrowed peers from a fixed name pool, and its edit request did not carry the actor name.

## Fix

`EditDocument` forwards the actor from `DocumentToolContext` and the worker accepts `editor.name`. `PeerPool.forEditor` gives parallel editors the same display label with distinct peers, and inline edits pass the first-party agent name.

## How it was found

_not recorded_

## Prevention

`crates/documents/src/inbound/toolset/edit_document/test.rs` tests actor propagation. `services/ai-editing-worker/src/ai-editing/awareness/awareness-source.test.ts` and `peer-pool.test.ts` cover named peers.

## Prior art

None found.
