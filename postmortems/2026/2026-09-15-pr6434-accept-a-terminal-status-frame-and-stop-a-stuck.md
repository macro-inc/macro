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
source: backfilled
---

# fix(cursor): accept a terminal status frame, and stop a stuck run killing the session

[#6434](https://github.com/macro-inc/macro/pull/6434), merged 2026-09-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

**Accept a terminal `status` as a terminal fact — in both layers.**
- `ingest_run`, and deliberately *not* a `break`: every recording in `fixtures/real` has `status` exactly four lines ahead of `result`, and `STREAM_QUIET_TIMEOUT` exists because that `result` can trail by minutes carrying the final text, PR url and tool-call closure. Set the outcome, keep reading.
- `ReplayMachine` — the durable half. Without it `terminal_status` stays `None`, so no `turn_complete` fires, open tool calls never close, and every replay renders the turn as though it never ended.

**Stop one stuck run bricking the session.** Recovery skips a run a turn already abandoned that Cursor still hasn't ended, leaving it pending for the cursor.com sweep. Narrow on purpose: a run still going that no turn gave up on is what the backfill exists to follow.

**Report giving up in words.** `SessionError::Rejected`, because `acp.rs:422` renders a `Cursor` report verbatim — that's how `service.rs:1140` reached a user. The turn still journals `Interrupted`, which is what distinguishes an abandoned run from a live one.

**Free the agent's run slot.** A wedged run holds Cursor's one-run-per-agent slot, so `agent_busy` burned another 15 minutes and failed anyway. The abandoned run is cancelled — terminal on Cursor's side, so it also finally gets something to reconcile against.

**`RunStatus::is_terminal`** factored out of `RunOutcome::is_terminal` (`model.rs`), so run listings, poll bodies and status frames all decide terminality one way. `Unknown` still counts as terminal, unchanged.

## How it was found

_not recorded_

## Prevention

`cargo test -p cursor_cloud_agents` — **144 passed**. fmt, clippy, `cargo x deps --check` clean.

Seven added:

| test | pins |
|---|---|
| `a_terminal_status_frame_closes_the_turn_without_a_result_frame` | the root cause — closes with **no** poll scripted, so it proves the frozen record was never consulted |
| `a_running_status_frame_does_not_close_the_turn` | a non-terminal `status` is framing, re-sent on every reconnect, and must close nothing |
| `an_unfinished_run_does_not_block_the_next_prompt` | the regression test for the reported case |
| `a_busy_agent_is_freed_by_cancelling_the_run_this_session_abandoned` | `agent_busy` releases rather than waiting out 450 attempts |
| `giving_up_on_an_unfinished_run_is_still_journalled_as_interrupted` | gave up ⇒ `Interrupted`, and nothing `Reconciled` |
| `a_run_that_never_ends_is_reported_in_words_the_prompter_can_act_on` | no `├`, no `.rs:` in what the user reads |
| `a_cancel_near_poll_exhaustion_still_reports_cancelled` | a stop near exhaustion still answers `Cancelled` |

I verified `an_unfinished_run_does_not_block_the_next_prompt` **fails without the fix** (disabled the skip, watched it die on recovery) rather than assuming it would.

## Prior art

_not recorded_
