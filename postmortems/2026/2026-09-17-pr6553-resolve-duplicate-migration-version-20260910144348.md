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
source: backfilled
---

# fix(db): resolve duplicate migration version 20260910144348

[#6553](https://github.com/macro-inc/macro/pull/6553), merged 2026-09-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Migration version `20260910144348` collides on main: PR #6423 (`messages_parent_aware_schema`) and PR #6465 (`add_claude_oauth_grants`) each generated the same sequential sqlx version and both merged, so a fresh `sqlx migrate run` aborts with a duplicate key on `_sqlx_migrations_pkey` immediately after the oauth-grants migration. This renames the parent-aware migration to a fresh trailing version `20260917174100` with identical SQL; because the run aborts before that migration ever applied, it becomes a clean unapplied version on the next run and the oauth-grants migration keeps its recorded checksum. Verified a fresh database migrates all 318 versions in order.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
