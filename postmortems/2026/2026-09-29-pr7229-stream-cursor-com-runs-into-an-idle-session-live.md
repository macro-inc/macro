---
pr: 7229
title: "fix(cursor): stream cursor.com runs into an idle session live"
date: 2026-09-29
area: "cursor"
crates:
  - "agent_harness"
  - "cursor_cloud_agents"
paths:
  - "crates/agent_harness/src/outbound/cursor/manager/test.rs"
  - "crates/cursor_cloud_agents/src/domain/service.rs"
  - "crates/cursor_cloud_agents/src/domain/service/test.rs"
  - "crates/cursor_cloud_agents/src/domain/service/test/fold.rs"
  - "crates/cursor_cloud_agents/src/testing.rs"
  - "docs/CURSOR_AGENT_TRANSPORT.md"
severity: user-facing
source: backfilled
---

# fix(cursor): stream cursor.com runs into an idle session live

[#7229](https://github.com/macro-inc/macro/pull/7229), merged 2026-09-29.

## Symptom

_not recorded_

## Root cause

`sync_foreign_runs` (the 1 s mirror of cursor.com activity) followed each run with `emit: false`. It asked the client to reload only once the run ended, so a live cursor.com conversation was invisible for as long as it ran.

The mirror also shares the reaper's `select!` loop and sends nothing over the pipe. After a long run, the reaper's overdue tick therefore saw minutes of "idle" and no turn holding the gate. It closed the pipe before the pump delivered the reload, and the finished answer never reached the session.

The mirror streamed live when it was introduced (#5849); #6233 made it silent when it added the journal and load-based recovery. The client fold never needed that: it already opens a turn for an unprompted `user_message_chunk` and closes it on `_session/turn_complete`.

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- `sync_streams_foreign_runs_live_once_and_checkpoints_them`: the run streams once, is checkpointed, asks for no reload, and a later load shows the same conversation.
- `a_prompt_waiting_behind_a_mirror_holds_the_rest_of_the_run_for_a_reload` (new): nothing lands in the waiting prompt's turn, a reload is requested, and there is no checkpoint.
- The fold harness (`replay_with_runs`) now folds the **live** mirror frames with the same generic fold machine the web client runs as WASM. It asserts that a later `session/load` folds to the identical conversation. That covers crash-recovered partial runs and the Macro-accepted run queued behind them.
- `load_waiting_for_an_active_backfill_replays_one_copy_through_fold`: a load that lands mid-mirror still shows one copy.
- `agent_harness` `an_idle_foreign_run_streams_live_to_the_host`: over the real pipe against the fake Cursor API, the run arrives live with its `user_message_chunk`, `_session/turn_complete` and checkpoint marker, with no `reload_required`. A later load shows both runs, and the ticks after it stay quiet.
- Existing tests that asserted "recovered history never streams live" for the sweep were updated. Where the old silent behaviour is still correct (a prompt's own catch-up, a failed catch-up), those tests pass unchanged.

`cargo test -p cursor_cloud_agents --lib`: 216 passed. `cargo test -p agent_harness --lib`: 328 passed. `just check` OK. `cargo clippy -p cursor_cloud_agents -p agent_harness --all-targets` shows nothing new; the one existing lint is in `codex/test/selection.rs`, which this PR doesn't touch.

Not exercised in a browser: reproducing it needs a run driven from cursor.com. The fold assertions above use the same fold the browser runs.

- `a_mirror_that_held_frames_back_keeps_the_rest_of_the_run_for_the_reload` (new, from review): a prompt that stops waiting does not let streaming resume.

## Prior art

_not recorded_
