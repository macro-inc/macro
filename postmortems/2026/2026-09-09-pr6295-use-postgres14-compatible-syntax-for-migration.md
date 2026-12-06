---
pr: 6295
title: "fix(db): use postgres14 compatible syntax for migration"
date: 2026-09-09
area: "db"
crates:
  - "macro_db_client"
paths:
  - ".pi/agents/db-checker.md"
  - "crates/macro_db_client/migrations/20260906060601_cursor_session_replay.down.sql"
  - "crates/macro_db_client/migrations/20260906060601_cursor_session_replay.up.sql"
severity: user-facing
source: enriched
---

# fix(db): use postgres14 compatible syntax for migration

[#6295](https://github.com/macro-inc/macro/pull/6295), merged 2026-09-09.

## Symptom

The cursor session replay migration used foreign-key syntax incompatible with PostgreSQL 14.

## Root cause

`20260906060601_cursor_session_replay.up.sql` used column-specific `ON DELETE SET NULL` on a composite foreign key.

## Fix

Clear the history start pointer through a delete trigger using PostgreSQL 14-compatible syntax. Drop the trigger and function in the down migration.

## How it was found

_not recorded_

## Prevention

`.pi/agents/db-checker.md` adds PostgreSQL 14 migration and SQL review requirements.

## Prior art

None found.
