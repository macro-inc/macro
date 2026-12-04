---
pr: 5943
title: "fix(agent_session): select external identity in find_all_for_thread"
date: 2026-08-26
area: "agent_session"
crates:
  - "agent_harness"
  - "agent_session"
paths:
  - ".sqlx/query-f99b8550fdb6c82da89f3b8a66142290daab84ae3b10f784825276a9f2ff6317.json"
  - "crates/agent_harness/src/inbound/kafka/test.rs"
  - "crates/agent_harness/src/outbound/cursor/manager/test.rs"
  - "crates/agent_harness/src/outbound/routing/test.rs"
  - "crates/agent_session/src/outbound/postgres.rs"
  - "crates/agent_session/src/outbound/postgres/test.rs"
severity: user-facing
source: backfilled
---

# fix(agent_session): select external identity in find_all_for_thread

[#5943](https://github.com/macro-inc/macro/pull/5943), merged 2026-08-26.

## Symptom

_not recorded_

## Root cause

#5699 added `find_all_for_thread` against the pre-#5849 `AgentSessionRow` shape. `sqlx::query_as!` then omitted `external_*` and `agent_session` failed to compile on main. That is what turns Typecheck, SDK generate, deploy binary builds, and Cloud Storage tests red on otherwise unrelated PRs.

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- Reproduced `error[E0063]` at `postgres.rs:343` with `SQLX_OFFLINE=true cargo check -p agent_session --lib`.
- Same command is green after the fix.
- `cargo test -p agent_session --lib`: 109 passed, including the new listing test.
- `cargo test -p agent_harness --lib --tests`: 105 passed.


<div><a href="https://cursor.com/agents/bc-51d186d8-7c5e-4198-8b88-b37c030a9ed9?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-51d186d8-7c5e-4198-8b88-b37c030a9ed9&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
