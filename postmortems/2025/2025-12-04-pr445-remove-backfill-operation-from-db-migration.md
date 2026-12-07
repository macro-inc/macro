---
pr: 445
title: "fix(macrodb): Remove backfill operation from db migration"
date: 2025-12-04
area: "macrodb"
crates: []
paths:
  - "rust/cloud-storage/macro_db_client/migrations/20251202193438_email_message_names.sql"
severity: user-facing
source: enriched
---

# fix(macrodb): Remove backfill operation from db migration

[#445](https://github.com/macro-inc/macro/pull/445), merged 2025-12-04.

## Symptom

The email name migration caused locks while updating messages in production, and the run was canceled.

## Root cause

The migration `20251202193438_email_message_names.sql` ran two bulk updates copying names from `email_contacts` into message and recipient rows with empty name columns.

## Fix

Remove both backfill updates and keep the column additions. Contact-name reads already fall back to `email_contacts`, so existing names can still be resolved.

## How it was found

Locks were observed during the production migration run.

## Prevention

No new regression test added.

## Prior art

None found.
