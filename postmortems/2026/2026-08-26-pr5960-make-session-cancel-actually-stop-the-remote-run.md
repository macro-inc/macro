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
source: backfilled
---

# fix(cursor): make session/cancel actually stop the remote run

[#5960](https://github.com/macro-inc/macro/pull/5960), merged 2026-08-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- `CursorSessionService::cancel` only issued the real `POST /runs/{run}/cancel` when this process's own in-memory `active_run` was populated. That's only ever set inside this process's own `prompt()` call, so a session restored after a restart or a run started from cursor.com's own website left it `None` — cancel fired the local cancellation token (so the client's UI stopped spinning) but silently skipped the remote call, leaving the run going on Cursor's side. Added a fallback: when there's no local record of the active run, `cancel()` now calls `list_runs` and cancels whichever run comes back `Creating`/`Running`.
- Cancelling abandons the run's stream instead of draining it, so a tool call still `running` at that moment never gets Cursor's own terminal `tool_call` frame — clients were left rendering it in-progress forever. `TranslateMachine` now tracks open (announced-but-not-terminal) call ids and closes them out as `Failed` when a turn ends via cancel.

## How it was found

_not recorded_

## Prevention

- [x] `cargo test -p cursor_cloud_agents` — 82 passed, including new tests: `cancel_on_a_restored_session_finds_the_run_from_cursor`, `cancel_on_a_restored_session_with_no_run_going_is_a_no_op`, `cancel_mid_tool_call_closes_it_as_failed`, plus 4 `TranslateMachine::close_open_calls` unit tests
- [x] `cargo clippy -p cursor_cloud_agents --all-targets` — clean
- [x] `cargo fmt` — clean

## Prior art

_not recorded_
