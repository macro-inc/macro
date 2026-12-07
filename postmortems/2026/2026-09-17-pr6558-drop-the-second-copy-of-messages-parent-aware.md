---
pr: 6558
title: "fix(db): drop the second copy of messages_parent_aware_schema"
date: 2026-09-17
area: "db"
crates:
  - "macro_db_client"
paths:
  - "crates/macro_db_client/migrations/20260917174100_messages_parent_aware_schema.sql"
severity: user-facing
source: enriched
---

# fix(db): drop the second copy of messages_parent_aware_schema

[#6558](https://github.com/macro-inc/macro/pull/6558), merged 2026-09-17.

## Symptom

The next database migration run would fail when applying columns already created by the other migration.

## Root cause

Two fixes for the same migration version collision merged identical parent-aware messages SQL under different versions.

## Fix

Delete `crates/macro_db_client/migrations/20260917174100_messages_parent_aware_schema.sql`. Keep the version already applied in development.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#6553](https://github.com/macro-inc/macro/pull/6553): renamed one copy of the colliding migration.
- [#6554](https://github.com/macro-inc/macro/pull/6554): deployed the duplicate under the version retained here.
