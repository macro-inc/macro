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
source: enriched
---

# fix(email): close backfill dedup race with a partial unique index

[#4097](https://github.com/macro-inc/macro/pull/4097), merged 2026-06-16.

## Symptom

Concurrent `/email/init` requests could create duplicate active backfill jobs for the same link.

## Root cause

The active-job precheck ran separately from `create_backfill_job`, leaving a race between checking and inserting.

## Fix

A partial unique index enforces one active job per link, and `backfill/job/insert.rs` uses `ON CONFLICT DO NOTHING`. Init, resync, and internal-create reuse the active job on conflict, and only a new job writes email link history.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/email_db_client/src/backfill/job/insert/test.rs` adds `create_backfill_job_dedupes_active_job`.

## Prior art

- [#4095](https://github.com/macro-inc/macro/pull/4095): Added the active-job precheck that this change makes atomic.
