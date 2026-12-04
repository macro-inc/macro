---
pr: 4097
title: "fix(email): close backfill dedup race with a partial unique index"
date: 2026-06-16
area: "email"
crates: []
paths:
  - "rust/cloud-storage/.sqlx/query-87097a992a2d5274660147d12a865b5717e0acaff30e5361c0d00018eeedece6.json"
  - "rust/cloud-storage/email_db_client/src/backfill/job/insert.rs"
  - "rust/cloud-storage/email_db_client/src/backfill/job/insert/test.rs"
  - "rust/cloud-storage/email_service/src/api/email/init.rs"
  - "rust/cloud-storage/email_service/src/api/email/links/resync.rs"
  - "rust/cloud-storage/email_service/src/api/internal/gmail/create.rs"
  - "rust/cloud-storage/macro_db_client/migrations/20260615224322_add_active_backfill_job_unique_index.sql"
severity: user-facing
source: backfilled
---

# fix(email): close backfill dedup race with a partial unique index

[#4097](https://github.com/macro-inc/macro/pull/4097), merged 2026-06-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Follow-up to #4095. The active-job pre-check there is check-then-create, so two concurrent `/email/init` calls could both pass it and create duplicate active backfill jobs. This adds a partial unique index (one active `Init`/`InProgress` job per link) and makes `create_backfill_job` `ON CONFLICT DO NOTHING` (returns `Option`); init, resync, and internal-create reuse the in-flight job on conflict rather than failing, and the `email_links_history` write now happens only for a genuinely new job. The migration is index-only — the one-off cleanup of pre-existing duplicate active jobs is deployed ahead of it.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
