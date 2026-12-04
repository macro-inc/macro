---
pr: 6491
title: "fix(cursor): a resumed session must not be stranded by a gap in its history"
date: 2026-09-16
area: "cursor"
crates:
  - "agent_harness"
  - "cursor_cloud_agents"
paths:
  - "crates/agent_harness/src/outbound/cursor/manager.rs"
  - "crates/cursor_cloud_agents/src/api.rs"
  - "crates/cursor_cloud_agents/src/api/wire.rs"
  - "crates/cursor_cloud_agents/src/domain/journal.rs"
  - "crates/cursor_cloud_agents/src/domain/model.rs"
  - "crates/cursor_cloud_agents/src/domain/ports.rs"
  - "crates/cursor_cloud_agents/src/domain/service.rs"
  - "crates/cursor_cloud_agents/src/domain/service/test.rs"
  - "crates/cursor_cloud_agents/src/testing.rs"
severity: user-facing
source: backfilled
---

# fix(cursor): a resumed session must not be stranded by a gap in its history

[#6491](https://github.com/macro-inc/macro/pull/6491), merged 2026-09-16.

## Symptom

_not recorded_

## Root cause

Resuming is supposed to be automatic. Cursor is a managed runtime, so `deliver` catches `Disconnected`, calls `containers.resume`, reattaches and retries the same action. `CursorContainerManager::resume` re-enters through `session/load`, which replays the journal.

That replay refuses if any run has frames but no recoverable original prompt. A run driven from cursor.com and mirrored here is exactly that shape. Cursor keeps a run's stream only briefly, and the stream is the one thing carrying a turn's opening message. Once it expires the run record left behind holds the final answer and not the question.

So the load fails, the attach never completes, and delivery reports the session as still disconnected. Every later prompt takes the same path. The session is unreachable for good.

The refusal is sound where it was written. `backfill_foreign_runs` uses it to decide whether recovered history may *replace* what the client is showing, and there leaving the existing view alone is right. `replay_session` calls the same function and inherits a refusal that means something else entirely on the load path.

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

`cargo test -p cursor_cloud_agents` — 156 pass. `cargo test -p agent_harness` — 209 pass.

New: `a_lost_prompt_is_recovered_from_the_cursor_conversation` and `an_ambiguous_conversation_match_recovers_nothing`. I verified the first genuinely exercises the recovery by disabling the call and watching it fail.

`an_expired_foreign_stream_falls_back_to_the_run_record` covered the old contract and now covers the new one: recovery still declines to ask for a reload, and an explicit load now succeeds, publishes the history it has, leaves the session promptable, and discards nothing captured.

Clippy and fmt clean on both crates, `cargo x deps --check` and `cargo x kafka-topics --check` clean.

Hexagonal boundary checked. The new capability is a port trait method on `CursorAgents` in `domain/ports.rs`; the HTTP call lives in the `api` outbound adapter; the decision about when to ask and what to trust lives in the domain service. No authorization is involved at this layer.

Not exercised in a browser: the change is backend projection with no user-visible surface of its own.

## Prior art

_not recorded_
