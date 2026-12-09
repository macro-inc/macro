---
pr: 7634
title: "fix(db): support PostgreSQL 14 in Slack archive migration"
date: 2026-10-06
area: "db"
crates:
  - "macro_db_client"
paths:
  - "crates/macro_db_client/migrations/20260930171728_slack_archive_import.sql"
  - "crates/macro_db_client/tests/slack_archive_unique_keys.sql"
severity: user-facing
source: enriched
---

# fix(db): support PostgreSQL 14 in Slack archive migration

[#7634](https://github.com/macro-inc/macro/pull/7634), merged 2026-10-06.

## Symptom

Production migration `20260930171728` stopped with a syntax error near `NULLS`.

## Root cause

The archive import migration used `UNIQUE NULLS NOT DISTINCT`, which PostgreSQL 14 does not support.

## Fix

The migration keeps the ordinary composite constraint and adds a partial unique index on job ID for null channel keys. This preserves uniqueness for both record shapes and keeps the existing conflict target.

## How it was found

The syntax error was reproduced on an isolated PostgreSQL 14.22 instance.

## Prevention

`crates/macro_db_client/tests/slack_archive_unique_keys.sql` covers null-key uniqueness, duplicate parts, distinct records, and the conflict target.

## Prior art

None found.
