---
pr: 652
title: "fix(email-service): Only create index if it doesn't already exist"
date: 2025-12-16
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/macro_db_client/migrations/20251212204146_email_delete_indices.sql"
severity: user-facing
source: backfilled
---

# fix(email-service): Only create index if it doesn't already exist

[#652](https://github.com/macro-inc/macro/pull/652), merged 2025-12-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Had to create these indexes outside of the transaction that sqlx uses, due to deadlocks in prod. Can only use the `CONCURRENTLY` command when creating an index outside of a transaction, so I had to do it manually. Updating the migration command to use `IF NOT EXISTS` so it will ignore the migration since it has already been done, and we can reach parity with the database migration status once again.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
