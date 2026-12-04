---
pr: 7082
title: "fix(cursor): let a stop reach a prompt stuck behind a foreign-run mirror"
date: 2026-09-28
area: "cursor"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "cursor_cloud_agents"
paths:
  - "crates/agent_harness/src/domain/pending.rs"
  - "crates/agent_harness/src/domain/queue.rs"
  - "crates/agent_harness/src/domain/service/queue.rs"
  - "crates/agent_harness/src/outbound/cursor/manager.rs"
  - "crates/agent_harness/src/outbound/cursor/manager/test.rs"
  - "crates/cursor_cloud_agents/src/domain/service.rs"
  - "crates/cursor_cloud_agents/src/domain/service/test.rs"
  - "docs/AGENT_GUIDE/observability.md"
  - "services/agent_harness_service/src/runtime_commands.rs"
severity: user-facing
source: backfilled
---

# fix(cursor): let a stop reach a prompt stuck behind a foreign-run mirror

[#7082](https://github.com/macro-inc/macro/pull/7082), merged 2026-09-28.

## Symptom

_not recorded_

## Root cause

`sync_foreign_runs` (the 1s mirror of cursor.com activity) → `backfill_foreign_runs` → `ingest_run` follows a still-running foreign run to its end while holding the session's `turn_gate`, and it did so with a fresh `CancellationToken::new()` that nothing could ever fire. When Cursor never ends that run, the mirror holds the gate indefinitely.

A Macro prompt arriving behind it (`run_turn`) waited on `turn_gate.lock().await` **before** installing its own cancel token, and then reset `state.cancelled = false`. So a Stop from the user fired the *previous* turn's token, did nothing to the wait, and would have been erased anyway. The harness had already `admit`/`mark_turn`-ed the session as busy, so every later prompt was `Queued` and — with no `TurnEnded` ever coming — never dispatched.

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Three new regression tests in `crates/cursor_cloud_agents/src/domain/service/test.rs`:

- `a_stop_ends_a_prompt_waiting_behind_a_mirror`
- `a_stop_ends_a_mirror_following_a_run_cursor_never_ends`
- `a_prompt_gives_up_on_the_turn_gate_after_the_busy_budget`

plus `a_pipe_held_open_past_its_deadline_warns_once_per_interval` in the Cursor manager tests.

`cargo test -p cursor_cloud_agents --lib`: 213 passed; `cargo test -p agent_harness --lib`: 318 passed. All three new service tests fail against the pre-fix `service.rs` (prompt hang, mirror never abandons the run, unbounded wait). `just check` OK; `cargo clippy -p cursor_cloud_agents -p agent_harness -p agent_harness_service` clean.

Not exercised in a browser: this VM has no AI provider keys, and the failure needs a run driven from cursor.com that Cursor never ends.


<div><a href="https://cursor.com/agents/bc-5c42be1b-a68f-4131-a23b-6b2cae487f18?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-5c42be1b-a68f-4131-a23b-6b2cae487f18&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
