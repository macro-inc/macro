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
source: backfilled
---

# fix(agent-harness): free the context lease before answering a reset

[#9768](https://github.com/macro-inc/macro/pull/9768), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

`a_running_turn_blocks_reset_and_completed_context_is_retained` failed intermittently with `ContextBusy` when the machine was busy, on CI and locally.

The cause is in the product. A context lease is an open transaction holding an advisory lock, and dropping it only queues the rollback, which a spawned task runs when the connection returns to the pool. So `start_fresh` and `retry` could answer while the lock was still held, and a reset made straight after got a false `ContextBusy` though nothing held the context.

## Fix

- `ConversationLease::release()` awaits the rollback. Dropping a lease still releases it on cancellation.
- `start_fresh` and `retry` release on every path once they hold the lease, so their held logic moves to `reset_held` and `retry_held`.
- `a_released_context_lease_is_free_at_once` and `a_refused_reset_leaves_the_context_free`: with `release` reduced to a drop they failed 30 of 30 and 28 of 30 runs; with the fix they passed 100 of 100 each.

The original test, with test and Postgres pinned to 4 CPUs with 16 busy loops, failed 4 of 300 runs before and 0 of 300 after. That gap alone is weak evidence; the regression tests are the stronger proof.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
