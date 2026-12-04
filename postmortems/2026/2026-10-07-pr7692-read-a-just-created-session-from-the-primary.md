---
pr: 7692
title: "fix(agent-session): read a just-created session from the primary"
date: 2026-10-07
area: "agent-session"
crates:
  - "complete_graph"
  - "document_storage_service"
  - "graphql_soup"
paths:
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/graphql_soup/src/lib.rs"
  - "crates/graphql_soup/src/loaders.rs"
  - "crates/graphql_soup/src/resolvers.rs"
  - "services/document_storage_service/src/api/context.rs"
  - "services/document_storage_service/src/api/graphql_soup.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: backfilled
---

# fix(agent-session): read a just-created session from the primary

[#7692](https://github.com/macro-inc/macro/pull/7692), merged 2026-10-07.

## Symptom

New agent sessions in prod sometimes fail with **"The agent could not be started: agent session is not accessible to this user"**. After a reload the session opens but is empty. Sending a message then works.

Datadog: 9 `agent.prompt` failures in 7 days, **all with `new_session: true`**, starting 2026-10-06 20:35Z, when #7206 shipped. Example trace `2ce2397c51986d7bf5f1faae3f3d459b`:

- 02:05:47.686 the harness writes the session (primary)
- 02:05:47.920 the web client loads it. Harness REST `GET /agent-sessions/{id}` returns **200**, but the GraphQL log query returns `agentSession: null`, so the client throws `AgentSessionAccessDenied`

## Root cause

GraphQL Soup in DSS reads from the **read replica**. Prod `macro-db-prod-read-replica` lag is routinely 1–9s. Since #7206 the client reads a brand-new session's log through `user.agentSession(id).log`, ~200ms after creating it. The replica doesn't have the row yet, the access-filtered lookup answers null, and the client treats that as a denial. The first prompt is never issued, which is why the session is empty after a reload.

The same lookup gates `agentSessionLogAppended`. The log's subscribe-then-query protocol also needs every row committed before the subscription, which a lagging replica cannot provide.

## Fix

- `AgentSessionEntityLoader`: a primary-backed Soup loader for single agent-session lookups. It has the same shape as the existing `InitiativeEntityLoader` and reuses its primary Soup service (renamed `primary_entity_soup`).
- The agent-session log loader reads the primary.
- Soup lists keep the replica.

## How it was found

_not recorded_

## Prevention

- New test `agent_session_is_read_from_the_primary_not_the_list_replica`: the replica loader holds nothing and the primary holds the session. Without the fix it fails with `agentSession: null` (the prod symptom); with the fix it passes.
- `cargo test -p graphql_soup -p complete_graph --lib`: all pass. I compiled with `SQLX_OFFLINE=true` because my local DB has drifted; these tests use fakes, not a DB.
- `cargo check -p document_storage_service --tests`, `cargo fmt --check`, `just check`: pass.

Not reproduced on a local stack: the local readonly URL is the same database, so there is no lag to race against.

## Prior art

_not recorded_
