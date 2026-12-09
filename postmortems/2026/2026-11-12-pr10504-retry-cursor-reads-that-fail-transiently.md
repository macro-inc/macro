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
source: enriched
---

# fix(cursor): retry Cursor reads that fail transiently

[#10504](https://github.com/macro-inc/macro/pull/10504), merged 2026-11-12.

## Symptom

A hosted agent turn surfaced a raw 503 from run listing even though the agent and its run had already started.

## Root cause

`cursor_cloud_agents/src/api.rs` retried the turn-start POSTs but made a single attempt to read JSON or list runs.

## Fix

`get_json` and `list_runs` share `get_for_text`. The helper retries 408, 429, and server errors on a bounded 1, 3, and 8 second schedule.

## How it was found

The run-list GET returned a provider “Server at capacity” response after agent creation.

## Prevention

`crates/cursor_cloud_agents/src/api/test.rs` covers recovering 503 and 429, a single 404 attempt, and sustained failure.

## Prior art

- [#6770](https://github.com/macro-inc/macro/pull/6770): Added retry behavior for requests that start turns.
