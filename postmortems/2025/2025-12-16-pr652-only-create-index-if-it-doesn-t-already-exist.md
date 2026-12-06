---
pr: 652
title: "fix(email-service): Only create index if it doesn't already exist"
date: 2025-12-16
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/macro_db_client/migrations/20251212204146_email_delete_indices.sql"
severity: user-facing
source: enriched
---

# fix(email-service): Only create index if it doesn't already exist

[#652](https://github.com/macro-inc/macro/pull/652), merged 2025-12-16.

## Symptom

The SQLx migration that adds email deletion indexes deadlocked in production. The indexes were created manually outside the migration transaction.

## Root cause

`20251212204146_email_delete_indices.sql` used ordinary `CREATE INDEX` statements in SQLx's transaction. The concurrent form used for the manual creation requires execution outside that transaction.

## Fix

Each of the four index statements in `rust/cloud-storage/macro_db_client/migrations/20251212204146_email_delete_indices.sql` now uses `IF NOT EXISTS`. SQLx can record the migration in environments where the indexes were already created, and the statements still create missing indexes.

## How it was found

The migration deadlocked during the production rollout.

## Prevention

The migration tolerates all four indexes already existing.

## Prior art

None found.
