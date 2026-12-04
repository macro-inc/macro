---
pr: 6293
title: "fix(agent_session): make agent-session teardown, turns, and auto-naming observable"
date: 2026-09-09
area: "agent_session"
crates:
  - "agent_harness"
  - "agent_session"
  - "cursor_cloud_agents"
  - "macro_entrypoint"
paths:
  - "crates/agent_harness/src/outbound/cursor/manager.rs"
  - "crates/agent_session/src/domain/service.rs"
  - "crates/agent_session/src/domain/session/actors.rs"
  - "crates/cursor_cloud_agents/src/domain/service.rs"
  - "crates/macro_entrypoint/src/lib.rs"
  - "crates/macro_entrypoint/src/test.rs"
  - "docs/AGENT_GUIDE/observability.md"
severity: user-facing
source: backfilled
---

# fix(agent_session): make agent-session teardown, turns, and auto-naming observable

[#6293](https://github.com/macro-inc/macro/pull/6293), merged 2026-09-09.

## Symptom

_not recorded_

## Root cause

Investigating a report of *"no stop button on this agent session — did it get stuck?"* ([session `01a086cd`](https://macro.com/app/agent/01a086cd-b47a-78fa-a10f-857771326527)) ended in a shrug, not because the telemetry was thin but because every field that would have settled it was missing. This PR adds those fields. It is **tracing only** — no behaviour changes, no fixes to the bugs it makes visible.

The session ran a 6-minute Cursor turn and then had its pipe closed at exactly 360.001s — the 12th tick of the 30s idle reaper. Whether the turn finished and the pipe was reaped after, or the reap killed a live turn, is still unknown. The questions that could not be answered:

| Question | Why it couldn't be answered |
| --- | --- |
| Did the turn finish, or was it cut off? | Nothing records a stop reason. |
| Did the reaper fire? | The reap is an `info!`, and `info!` doesn't reach Datadog. |
| Did a `disconnected` event land, and who wrote it? | No span covers the session log or `mark_disconnected`. |
| Which Cursor run served this Macro session? | No span carries both ids. |

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- `cargo test -p macro_entrypoint` — 11 passed, including 2 new filter regression tests.
- `cargo test -p agent_harness` — 149 passed, including `an_idle_pipe_is_shut_down`, which covers the reaper path.
- `cargo check -p cursor_cloud_agents -p agent_harness -p agent_session` — clean.
- `just check` — clean. `cargo clippy` on all four crates — clean.

**Blocked by environment:** `cargo test -p cursor_cloud_agents` could not run. My local DB has a migration applied from another branch, so `sqlx migrate run` refuses, and the offline cache lacks test-only queries. Fixing it needs a DB reset, which I didn't do. This crate's tests need a run on CI or a clean DB. The change to it adds no SQL.

## Prior art

_not recorded_
