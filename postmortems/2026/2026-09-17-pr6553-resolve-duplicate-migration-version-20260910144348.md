---
pr: 6553
title: "fix(db): resolve duplicate migration version 20260910144348"
date: 2026-09-17
area: "db"
crates:
  - "macro_db_client"
paths:
  - "crates/macro_db_client/migrations/20260917174100_messages_parent_aware_schema.sql"
severity: user-facing
source: enriched
---

# fix(db): resolve duplicate migration version 20260910144348

[#6553](https://github.com/macro-inc/macro/pull/6553), merged 2026-09-17.

## Symptom

A fresh SQLx migration run aborted with a duplicate key on `_sqlx_migrations_pkey`.

## Root cause

The OAuth grants and parent-aware messages migrations shared version `20260910144348`. SQLx keyed both by that same version.

## Fix

The parent-aware migration moves to `20260917174100_messages_parent_aware_schema.sql` with the same SQL. The OAuth grants migration retains its version and recorded checksum.

## How it was found

A fresh migration run hit the duplicate key immediately after the OAuth grants migration.

## Prevention

No new regression test added. The PR records a fresh database applying all 318 versions after the rename.

## Prior art

- [#6423](https://github.com/macro-inc/macro/pull/6423): Added the parent-aware migration with the colliding version.
- [#6465](https://github.com/macro-inc/macro/pull/6465): Added the OAuth grants migration with the same version.
