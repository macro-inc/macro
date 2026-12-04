---
pr: 7203
title: "fix(agents): a private agent's channel watches its session, not steers it"
date: 2026-10-02
area: "agents"
crates:
  - "agent_session"
  - "entity_access"
paths:
  - ".sqlx/query-6bf4a202d18927cb11bbc49cd3c8afee35cb36bda2e7aa621316f36a6b62873e.json"
  - "crates/agent_session/src/domain/sharing.rs"
  - "crates/agent_session/src/domain/sharing/test.rs"
  - "crates/agent_session/src/outbound/postgres.rs"
  - "crates/agent_session/src/outbound/postgres/sharing/test.rs"
  - "crates/agent_session/src/outbound/postgres/test.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/agent_session_access.rs"
severity: user-facing
source: enriched
---

# fix(agents): a private agent's channel watches its session, not steers it

[#7203](https://github.com/macro-inc/macro/pull/7203), merged 2026-10-02.

## Symptom

The originating channel received edit access when a private agent session was created from a mention.

## Root cause

In `agent_session/src/outbound/postgres.rs`, session creation always issued the same channel grant without checking bot ownership.

## Fix

The repository looks up ownership during creation and uses `originating_channel_access` to grant View for privately owned agents and Edit for shared agents.

## How it was found

_not recorded_

## Prevention

`agent_session/src/domain/sharing/test.rs` and the PostgreSQL `the_originating_channel_steers_only_shared_agents_sessions` test cover private, team, and system grants.

## Prior art

- [#6780](https://github.com/macro-inc/macro/pull/6780): Defined the agent session sharing behavior that this grant refines.
