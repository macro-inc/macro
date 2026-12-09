---
pr: 7417
title: "fix(databases): recover sessions after harness crashes"
date: 2026-10-03
area: "databases"
crates:
  - "agent_harness_service"
  - "agent_session"
  - "macro_db_client"
  - "web"
paths:
  - ".sqlx/query-1f6ed68aaa85344fb41877eed44c812033c50618fdbf219db80a117728d55577.json"
  - ".sqlx/query-2ea2a143eab94461f62be76320578f818dd75d5e15944b8775a07e48c43edb66.json"
  - ".sqlx/query-371919c2f02efd5c97e1e6984b71befa1b08b98324811df8690ab8cfb93b4db8.json"
  - ".sqlx/query-4d39d272b9f8678f700d610d709d23f58be0641f0fdb1423f4c5ee05d2ff2580.json"
  - ".sqlx/query-6e63c4aee5b0f3ac09cfa9ffa74822979b9683912ff2e8e533ed3d500b5a470c.json"
  - ".sqlx/query-8f52bf06163f2e1faf97cf5fe59f7b1931138ca4496e88f33c6e1f11b2cfb108.json"
  - ".sqlx/query-bb979ea2a2e956068325620d27daa7d28f34613dd595c17bf9d2081087701aee.json"
  - ".sqlx/query-c5dfb8f0e980af93d0bcf1074cbdb0f51245d49823426957bba536448decb274.json"
  - ".sqlx/query-eb60dd19b82fe337de7932ee2b6562f97f2c87c69a471dd2121e9de03bbe0764.json"
  - ".sqlx/query-f9b31bd7f8a1e12e7e547c9921e8f0ce8042a5dcbad0378ced090d5f88395b45.json"
  - "apps/web/src/lib/core/agent-session/AgentSession.test.ts"
  - "apps/web/src/lib/core/agent-session/AgentSession.ts"
  - "apps/web/src/lib/queries/agent-session/log.ts"
  - "crates/agent_session/src/domain/mod.rs"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/domain/recovery.rs"
  - "crates/agent_session/src/outbound/postgres.rs"
  - "crates/agent_session/src/outbound/postgres/recovery.rs"
  - "crates/agent_session/src/outbound/postgres/test.rs"
  - "crates/agent_session/src/outbound/postgres/test/recovery.rs"
  - "crates/macro_db_client/migrations/20261002221926_index_agent_session_manager.down.sql"
  - "crates/macro_db_client/migrations/20261002221926_index_agent_session_manager.up.sql"
  - "docs/AGENT_GUIDE/ai-chat.md"
  - "services/agent_harness_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(databases): recover sessions after harness crashes

[#7417](https://github.com/macro-inc/macro/pull/7417), merged 2026-10-03.

## Symptom

A crashed harness replica could leave an agent session showing Working indefinitely, including after reopening it.

## Root cause

An expired harness owner could leave its session and turn state active without a disconnect event in the authoritative log.

## Fix

The recovery sweep locks and rechecks the expired heartbeat and ownership fence before appending a disconnect event. `AgentSession.ts` reloads the log while buffering live events and retries transient read failures with bounded delays.

## How it was found

_not recorded_

## Prevention

`crates/agent_session/src/outbound/postgres/test/recovery.rs` covers heartbeat and takeover races, concurrent recovery, bounded batches, and log ordering. `apps/web/src/lib/core/agent-session/AgentSession.test.ts` covers resync and live events.

## Prior art

- [#7024](https://github.com/macro-inc/macro/pull/7024): Addressed routing around a draining harness replica in the same ownership lifecycle.
