---
pr: 12016
title: "fix(agent): close a retried reply's announced tool calls at once"
date: 2026-11-26
area: "agent"
crates:
  - "agent"
  - "agent_inmem"
paths:
  - "crates/agent/AGENTS.md"
  - "crates/agent/src/accumulator.rs"
  - "crates/agent/src/hook.rs"
  - "crates/agent/src/stream.rs"
  - "crates/agent/src/test/test_hook.rs"
  - "crates/agent_inmem/AGENTS.md"
  - "crates/agent_inmem/src/domain/agent.rs"
  - "crates/agent_inmem/src/domain/agent/test.rs"
severity: user-facing
source: backfilled
---

# fix(agent): close a retried reply's announced tool calls at once

[#12016](https://github.com/macro-inc/macro/pull/12016), merged 2026-11-26.

## Symptom

_not recorded_

## Root cause

Sometimes one model reply calls a tool that is in the searchable catalog but was not loaded, alongside calls that are valid. The stream bridge loads the missing tool and returns `InvalidToolCallAction::Retry`. rig then throws away the whole reply and asks the model again, so the valid calls in that reply never run. Before that happens, the bridge has already announced those calls to the transcript as `pending` rows. Nothing ever finished them, so they stayed pending until the turn ended. Then `agent_inmem` closed them as `failed` with no output.

In one scheduled session, an `ExecuteCode` call stayed pending for 27.9 s next to the retried `ExecuteCode` call that actually ran. It then showed up as a failed program with a `null` result. Over the last 7 days, 34 `ExecuteCode` tool spans failed with no `source` argument, one per session, across all users. The `execute_tool` telemetry also counted each of them as a failed tool lasting the rest of the turn.

## Fix

- `crates/agent/src/stream.rs`: add `StreamPart::ToolCallDropped { id }`, for a started call that will never finish.
- `crates/agent/src/hook.rs`: when `handle_invalid_tool_call` returns `Retry`, send `ToolCallDropped` for every call the bridge announced but that never finished. In rig 0.41 a streamed reply's tools run only after its stream ends, and a disallowed call is never announced. So at that point `started` holds exactly the discarded reply's announced calls.
- `crates/agent/src/accumulator.rs`: a dropped call is not persisted. That is already true today, because only finished calls are.
- `crates/agent_inmem/src/domain/agent.rs`: a dropped call's row closes `failed` straight away, with the reason in `rawOutput.error` (`DROPPED_TOOL_CALL`). It is also removed from the open calls, so the turn's end doesn't close it a second time.
- Tests in `crates/agent/src/test/test_hook.rs` and `crates/agent_inmem/src/domain/agent/test.rs`, plus notes in both `AGENTS.md` files.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/agent/src/test/test_hook.rs`

## Prior art

_not recorded_
