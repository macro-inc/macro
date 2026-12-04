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
source: backfilled
---

# fix(cursor): resume a dropped run stream instead of polling out the run

[#6459](https://github.com/macro-inc/macro/pull/6459), merged 2026-09-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

`cargo test -p cursor_cloud_agents --no-default-features`: 153 pass. New: resume carries the last id and delivers post-drop text; sticky status not journaled twice; a resumed stream continues a partially captured prefix without duplication; exhausted reconnects fall to polling and still end the turn; `Expired` stops retrying; `InvalidResumePosition` reconnects exactly once blind; a quiet stream reconnects while the run is running; the new journal variant round-trips and replays to nothing. `cargo fmt`, clippy per crate, `cargo check --workspace`, `cargo x deps --check`, `cargo x kafka-topics --check` clean. Clippy over both `cursor_cloud_agents` and `agent_harness` in one invocation hits a pre-existing stale-`.sqlx` failure in the untouched `postgres_journal` test module; per-crate runs are clean.

**End to end on a local stack** (`just run_local --instance artifacts --with-chrome`, harness built from this branch, a Bun stand-in for api.cursor.com that cuts the first stream connection after the third assistant word and honours `Last-Event-ID` with the sticky id-less `status` frame first): the stand-in cut the connection after event 8; 0.5 s later the harness reconnected with `Last-Event-ID=1789576961497-8` and the stand-in resumed at event 9. The Cursor journal holds `StreamInterrupted { reason: "error decoding response body", last_event_id: "…-8", attempt: 1 }` followed by the resumed records, the result, and `Reconciled`; the transcript shows the whole sentence including the words streamed after the drop; the harness logged `WARN Cursor stream interrupted; reconnecting` and `INFO Cursor stream resumed` with the `cursor.stream.*` fields. Not exercised against api.cursor.com itself; the next real drop will show up in Datadog under those fields.

## Prior art

_not recorded_
