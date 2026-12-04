---
pr: 13231
title: "fix(agent-session): keep an ended turn from reading as running"
date: 2026-12-03
area: "agent-session"
crates:
  - "agent_session"
paths:
  - ".sqlx/query-b78ac57b835cba930861a3a2ede47198ad602826d0d883a95c9826129ce78155.json"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/domain/service.rs"
  - "crates/agent_session/src/domain/service/test.rs"
  - "crates/agent_session/src/outbound/postgres.rs"
  - "crates/agent_session/src/outbound/postgres/test.rs"
  - "crates/agent_session/src/testing.rs"
severity: user-facing
source: backfilled
---

# fix(agent-session): keep an ended turn from reading as running

[#13231](https://github.com/macro-inc/macro/pull/13231), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

MACRO-7358: the agent working animation spins for hours after a declined tool approval or an agent error.

## Fix

Writers with no session claim (held tool-call notices, disconnect markers) now append through `create_projected_if_current`, which locks the session row and stores the frame and its turn state only if no frame was stored after the log their fold read. Otherwise they fold again, and after three tries they store the frame without a turn state.

## How it was found

_not recorded_

## Prevention

- New `an_out_of_band_frame_folded_before_a_failure_keeps_the_turn_failed` reproduces the bug: before the fix it reads `Running`, after it `Failed`.
- New Postgres test `a_checked_projection_is_refused_once_the_log_has_moved`: a stale fold stores nothing and leaves `failed` in place.
- `cargo test -p agent_session --lib` passes (611 tests) against a local migrated database, and so do clippy and `just check`.
- The new log query is a `LIMIT 1` backward scan of `agent_session_log_session_order`, the same lookup the insert already does.
- Sessions already stuck at `running` are not repaired here. They settle on their next prompt.

## Prior art

_not recorded_
