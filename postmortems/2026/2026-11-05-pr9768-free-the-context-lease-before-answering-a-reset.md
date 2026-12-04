---
pr: 9768
title: "fix(agent-harness): free the context lease before answering a reset"
date: 2026-11-05
area: "agent-harness"
crates:
  - "agent_harness"
paths:
  - "crates/agent_harness/src/domain/conversation_turns.rs"
  - "crates/agent_harness/src/domain/conversations.rs"
  - "crates/agent_harness/src/outbound/conversation_turns.rs"
  - "crates/agent_harness/src/outbound/conversation_turns/test.rs"
severity: user-facing
source: enriched
---

# fix(agent-harness): free the context lease before answering a reset

[#9768](https://github.com/macro-inc/macro/pull/9768), merged 2026-11-05.

## Symptom

A reset immediately after a completed context operation could return `ContextBusy` intermittently.

## Root cause

Dropping a context lease only scheduled rollback, leaving the advisory lock held after the previous request returned.

## Fix

Add an awaited `ConversationLease::release` and call it on the held paths of `start_fresh` and `retry`. Keep drop cleanup for cancellation.

## How it was found

The existing running-turn reset test intermittently failed locally and in CI.

## Prevention

`crates/agent_harness/src/outbound/conversation_turns/test.rs` adds `a_released_context_lease_is_free_at_once` and checks immediate release after a refused reset.

## Prior art

None found.
