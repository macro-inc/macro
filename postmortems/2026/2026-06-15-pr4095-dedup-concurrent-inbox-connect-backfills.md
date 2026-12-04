---
pr: 4095
title: "fix(email): dedup concurrent inbox connect backfills"
date: 2026-06-15
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/api/email/init.rs"
severity: user-facing
source: backfilled
---

# fix(email): dedup concurrent inbox connect backfills

[#4095](https://github.com/macro-inc/macro/pull/4095), merged 2026-06-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Concurrent `/email/init` calls for the same inbox upsert the same link and each enqueued a backfill, so one connect could start two duplicate in-flight backfills plus duplicate `email_links_history` rows (wasteful double Gmail sync, and the seed for the rate-limit churn fixed in #4093). Before creating the job, reuse an existing `Init`/`InProgress` backfill for the link instead of starting a second. A small concurrency window remains between the check and the insert; a partial unique index on `(link_id) WHERE status IN ('Init','InProgress')` would close it fully.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
