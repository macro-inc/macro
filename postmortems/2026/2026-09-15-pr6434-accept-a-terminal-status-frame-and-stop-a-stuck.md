---
pr: 6434
title: "fix(cursor): accept a terminal status frame, and stop a stuck run killing the session"
date: 2026-09-15
area: "cursor"
crates:
  - "cursor_cloud_agents"
paths:
  - "crates/cursor_cloud_agents/src/domain/journal.rs"
  - "crates/cursor_cloud_agents/src/domain/model.rs"
  - "crates/cursor_cloud_agents/src/domain/service.rs"
  - "crates/cursor_cloud_agents/src/domain/service/test.rs"
severity: user-facing
source: enriched
---

# fix(cursor): accept a terminal status frame, and stop a stuck run killing the session

[#6434](https://github.com/macro-inc/macro/pull/6434), merged 2026-09-15.

## Symptom

A finished hosted agent run timed out and prevented every later prompt in its session.

## Root cause

Only `CursorEvent::Result` established an outcome. The service ignored a terminal `Status`, then polled the stale run record and failed reconciliation before subsequent prompts.

## Fix

Treat terminal `Status` events as evidence of completion in `service.rs` and `journal.rs`. Close open tool calls during replay and surface an actionable error for a run that genuinely never ends.

## How it was found

The run journal showed a `FINISHED` status without a result frame, while the polled run record stayed at `RUNNING`.

## Prevention

The hosted agent service tests cover a run that never ends and the error shown to the caller.

## Prior art

None found.
