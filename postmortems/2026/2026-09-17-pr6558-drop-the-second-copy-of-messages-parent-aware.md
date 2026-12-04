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
source: backfilled
---

# fix(db): drop the second copy of messages_parent_aware_schema

[#6558](https://github.com/macro-inc/macro/pull/6558), merged 2026-09-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

#6554 and #6553 each renamed the colliding messages_parent_aware_schema migration to a fresh version and both merged, so main now has identical SQL under 20260917175816 and 20260917174100. Dev already applied 20260917175816 through the #6554 deploy, so this deletes the 20260917174100 copy; leaving both would make the next migrate run fail on columns that already exist.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
