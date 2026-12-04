---
pr: 10504
title: "fix(cursor): retry Cursor reads that fail transiently"
date: 2026-11-12
area: "cursor"
crates:
  - "cursor_cloud_agents"
paths:
  - "crates/cursor_cloud_agents/AGENTS.md"
  - "crates/cursor_cloud_agents/src/api.rs"
  - "crates/cursor_cloud_agents/src/api/test.rs"
severity: user-facing
source: backfilled
---

# fix(cursor): retry Cursor reads that fail transiently

[#10504](https://github.com/macro-inc/macro/pull/10504), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

A Cursor turn lists the agent's runs right after it creates the agent. Cursor answered that GET with `503 {"code":"unavailable","message":"Server at capacity"}`, and the turn failed with the raw error even though the agent and its run had already started. Only the two POSTs that start a turn retried transient statuses. Reads did not.

## Fix

- JSON reads (`get_json`) and the paginated run list (`list_runs`) now share one GET helper, `get_for_text`. It retries 429, 408 and 5xx on a 1s, 3s, 8s schedule and returns the last answer once the budget runs out, so an outage still fails with the same error as before.
- Cancel, archive, the run poll and the SSE stream keep their existing behavior.
- Tests cover a 503 run listing that recovers, a 429 JSON read that recovers, a 404 that is asked only once, and an outage that outlasts the budget.
- `AGENTS.md` now records which calls retry.

Macro agent session: https://macro.com/app/agent/6dd54459-15c1-5f85-879f-f0e6c25ee31f

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
