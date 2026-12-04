---
pr: 6554
title: "fix(db): renumber messages_parent_aware_schema off the duplicated migration version"
date: 2026-09-17
area: "db"
crates:
  - "macro_db_client"
paths:
  - "crates/macro_db_client/migrations/20260917175816_messages_parent_aware_schema.sql"
severity: user-facing
source: enriched
---

# fix(db): renumber messages_parent_aware_schema off the duplicated migration version

[#6554](https://github.com/macro-inc/macro/pull/6554), merged 2026-09-17.

## Symptom

Fresh SQLx migrations failed with a duplicate migration key, and development had skipped
the messages schema migration.

## Root cause

The messages-parent schema and OAuth grants migrations shared integer version
`20260910144348`, which SQLx uses as the migration key. The OAuth filename sorted first.

## Fix

`crates/macro_db_client/migrations/20260917175816_messages_parent_aware_schema.sql`
moves the messages migration to an unused later version. The OAuth grants migration
keeps the version already recorded in development.

## How it was found

A fresh migration failed with a duplicate `_sqlx_migrations_pkey`, and the development
migration history showed that only the OAuth migration applied.

## Prevention

No new regression test added.

## Prior art

- [#6423](https://github.com/macro-inc/macro/pull/6423): Adds the colliding messages schema migration.
- [#6465](https://github.com/macro-inc/macro/pull/6465): Adds the OAuth grants migration with the same version.
