---
pr: 5960
title: "fix(cursor): make session/cancel actually stop the remote run"
date: 2026-08-26
area: "cursor"
crates:
  - "cursor_cloud_agents"
paths:
  - "crates/cursor_cloud_agents/src/domain/service.rs"
  - "crates/cursor_cloud_agents/src/domain/service/test.rs"
  - "crates/cursor_cloud_agents/src/domain/translate.rs"
  - "crates/cursor_cloud_agents/src/domain/translate/test.rs"
severity: user-facing
source: enriched
---

# fix(cursor): make session/cancel actually stop the remote run

[#5960](https://github.com/macro-inc/macro/pull/5960), merged 2026-08-26.

## Symptom

Cancel could stop the local spinner while the remote run continued. A tool call active at cancellation could then stay marked in progress.

## Root cause

The session service skipped remote cancellation when in-memory `active_run` was unset. Ending the stream also skipped terminal frames for open tools.

## Fix

Have `CursorSessionService::cancel` list remote runs when it lacks a local run ID and cancel an active result. Have `TranslateMachine` close open tool calls as failed when a turn is canceled.

## How it was found

_not recorded_

## Prevention

Cover restored sessions and canceled tool calls in `crates/cursor_cloud_agents/src/domain/service/test.rs` and `translate/test.rs`.

## Prior art

None found.
