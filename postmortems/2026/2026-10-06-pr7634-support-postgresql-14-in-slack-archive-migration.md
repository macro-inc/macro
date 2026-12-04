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
source: backfilled
---

# fix(db): support PostgreSQL 14 in Slack archive migration

[#7634](https://github.com/macro-inc/macro/pull/7634), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Production deployment stops at migration `20260930171728` with `syntax error at or near "NULLS"`. Production is configured for PostgreSQL 14.22, while `UNIQUE NULLS NOT DISTINCT` requires PostgreSQL 15+. Use PostgreSQL 14-compatible uniqueness enforcement so the migration can complete without upgrading the database.

## How it was found

_not recorded_

## Prevention

- Reproduced the original syntax error in an isolated PostgreSQL 14.22 container, then applied the complete repaired Slack archive migration successfully with SQLx using minimal prerequisite tables.
- Applied the original migration on PostgreSQL 16.0, updated its checksum, and confirmed SQLx accepts the repaired source without replaying it.
- Passed the uniqueness regression SQL on both PostgreSQL versions.
- `git diff --check` and `just check` passed.

## Prior art

_not recorded_
