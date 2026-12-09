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
source: enriched
---

# fix(agent_session): select external identity in find_all_for_thread

[#5943](https://github.com/macro-inc/macro/pull/5943), merged 2026-08-26.

## Symptom

CI jobs that compiled agent sessions failed on main with Rust error `E0063`.

## Root cause

`find_all_for_thread` in `agent_session/src/outbound/postgres.rs` built an `AgentSessionRow` without selecting the external identity columns added to the row type.

## Fix

The query left-joins external session identity, selects the expected aliases, and qualifies the creation timestamp. The harness test doubles implement the new listing method, and the channel event fixture supplies its kind.

## How it was found

An offline check of the agent session crate reproduced the missing-field compile error.

## Prevention

`crates/agent_session/src/outbound/postgres/test.rs` adds `find_all_for_thread_returns_every_session_on_the_thread` to cover listing and external identity.

## Prior art

- [#5699](https://github.com/macro-inc/macro/pull/5699): Introduced the thread listing query.
- [#5849](https://github.com/macro-inc/macro/pull/5849): Changed the session row shape to include external identity.
