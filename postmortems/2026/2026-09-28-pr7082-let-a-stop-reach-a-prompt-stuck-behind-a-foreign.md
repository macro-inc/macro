---
pr: 7082
title: "fix(cursor): let a stop reach a prompt stuck behind a foreign-run mirror"
date: 2026-09-28
area: "cursor"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "cursor_cloud_agents"
paths:
  - "crates/agent_harness/src/domain/pending.rs"
  - "crates/agent_harness/src/domain/queue.rs"
  - "crates/agent_harness/src/domain/service/queue.rs"
  - "crates/agent_harness/src/outbound/cursor/manager.rs"
  - "crates/agent_harness/src/outbound/cursor/manager/test.rs"
  - "crates/cursor_cloud_agents/src/domain/service.rs"
  - "crates/cursor_cloud_agents/src/domain/service/test.rs"
  - "docs/AGENT_GUIDE/observability.md"
  - "services/agent_harness_service/src/runtime_commands.rs"
severity: user-facing
source: enriched
---

# fix(cursor): let a stop reach a prompt stuck behind a foreign-run mirror

[#7082](https://github.com/macro-inc/macro/pull/7082), merged 2026-09-28.

## Symptom

An agent session stopped dispatching prompts. Stop left the session busy and later prompts queued.

## Root cause

The foreign-run mirror held `turn_gate` while following an open run with a token that could not be cancelled. The next prompt waited before installing its own cancellation state.

## Fix

The Cursor service makes the mirror and prompt gate wait cancellable and gives the wait a time budget. The harness logs queued prompts and pipes held beyond their idle deadline.

## How it was found

Production traces showed a forwarded prompt without a run start or turn end, and a foreign-run ingestion trace identified the gate holder.

## Prevention

`cursor_cloud_agents/src/domain/service/test.rs` covers cancelling each wait and the busy budget. `agent_harness/src/outbound/cursor/manager/test.rs` covers rate-limited idle warnings.

## Prior art

None found.
