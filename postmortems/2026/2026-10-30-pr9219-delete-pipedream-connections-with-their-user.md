---
pr: 9219
title: "fix(granola): delete Pipedream connections with their user"
date: 2026-10-30
area: "granola"
crates:
  - "fixtures"
  - "macro_db_client"
  - "pipedream_mcp"
  - "src"
paths:
  - "crates/macro_db_client/migrations/20261030154833_pipedream_connections_cascade_with_user.sql"
  - "crates/pipedream_mcp/fixtures/users.sql"
  - "crates/pipedream_mcp/src/outbound/pg_connection_repo/test.rs"
severity: user-facing
source: backfilled
---

# fix(granola): delete Pipedream connections with their user

[#9219](https://github.com/macro-inc/macro/pull/9219), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Granola sync fails in prod on every reconcile tick with
`granola_sync_connections_user_id_fkey`. `pipedream_mcp_connections` has no
foreign key to `"User"`, so deleting a user leaves their enabled Granola
connection behind. Reconcile (every 30 seconds) tries to start sync for each
orphan, and the `granola_sync_connections` insert fails. Four orphans
currently produce four warnings per tick.

## Fix

- Migration `20261030154833_pipedream_connections_cascade_with_user`: delete
  connections whose user no longer exists, then add
  `pipedream_mcp_connections.user_id → "User"(id)` with
  `ON UPDATE CASCADE ON DELETE CASCADE`, matching `granola_sync_connections`.
  The table is small; `lock_timeout` keeps the brief lock on `"User"` bounded.
- `pipedream_mcp` DB tests: connections are deleted with their user, follow a
  renamed user, and can't be saved for a missing user. The existing overlay
  test now saves for a fixture user, since the FK rejects unknown users.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
