---
pr: 6459
title: "fix(cursor): resume a dropped run stream instead of polling out the run"
date: 2026-09-16
area: "cursor"
crates:
  - "agent_harness"
  - "cursor_cloud_agents"
paths:
  - "crates/agent_harness/src/outbound/cursor/manager.rs"
  - "crates/cursor_cloud_agents/src/api.rs"
  - "crates/cursor_cloud_agents/src/domain/journal.rs"
  - "crates/cursor_cloud_agents/src/domain/journal/test.rs"
  - "crates/cursor_cloud_agents/src/domain/ports.rs"
  - "crates/cursor_cloud_agents/src/domain/service.rs"
  - "crates/cursor_cloud_agents/src/domain/service/test.rs"
  - "crates/cursor_cloud_agents/src/testing.rs"
severity: user-facing
source: enriched
---

# fix(cursor): resume a dropped run stream instead of polling out the run

[#6459](https://github.com/macro-inc/macro/pull/6459), merged 2026-09-16.

## Symptom

After a Cursor run stream dropped mid-run, later tool results and assistant output could disappear from the transcript even though the run finished.

## Root cause

The ingestion loop broke out on a transport error and polled terminal status without replaying missed events.

## Fix

The stream adapter sends the last received event ID on reconnection. Ingestion journals interruptions and attempts to resume while the stream is retained, with polling as the fallback when resume is unavailable.

## How it was found

The PR body records SSE body decoding errors during long tool calls.

## Prevention

 `cursor_cloud_agents/src/domain/service/test.rs` covers resume, deduplication, retry exhaustion, invalid positions, expiration, and quiet streams. `src/domain/journal/test.rs` covers interruption replay.

## Prior art

- [#6233](https://github.com/macro-inc/macro/pull/6233): Addressed recovery for runs missed on the same provider path.
