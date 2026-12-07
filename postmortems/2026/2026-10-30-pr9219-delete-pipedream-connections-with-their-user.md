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
source: enriched
---

# fix(granola): delete Pipedream connections with their user

[#9219](https://github.com/macro-inc/macro/pull/9219), merged 2026-10-30.

## Symptom

Connector sync reconciliation repeatedly failed in production for connections whose users had been deleted.

## Root cause

`pipedream_mcp_connections` had no user foreign key, so enabled orphan connections were picked up for sync and failed a downstream user foreign key.

## Fix

`20261030154833_pipedream_connections_cascade_with_user.sql` removes orphan connections and adds a cascading foreign key for user updates and deletes. The connection rows now follow the user lifecycle.

## How it was found

Production reconciliation logged the sync connection foreign-key violation on repeated ticks.

## Prevention

`crates/pipedream_mcp/src/outbound/pg_connection_repo/test.rs` covers user deletion, rename, and rejection of a connection without a user.

## Prior art

None found.
