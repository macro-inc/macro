---
pr: 4095
title: "fix(email): dedup concurrent inbox connect backfills"
date: 2026-06-15
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/api/email/init.rs"
severity: user-facing
source: enriched
---

# fix(email): dedup concurrent inbox connect backfills

[#4095](https://github.com/macro-inc/macro/pull/4095), merged 2026-06-15.

## Symptom

Concurrent requests to connect the same inbox could enqueue duplicate backfills and write duplicate history rows.

## Root cause

The `/email/init` handler upserted the same link for both calls but created a new backfill regardless of an active one.

## Fix

In `rust/cloud-storage/email_service/src/api/email/init.rs`, look up an active backfill for the link and return its job ID when one exists. A race remains if both requests check before either inserts.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4093](https://github.com/macro-inc/macro/pull/4093): addressed rate-limit churn linked to duplicate inbox backfill work.
