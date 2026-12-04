---
pr: 3599
title: "fix(db): drop email_links.macro_id unique index to unblock multi-inbox"
date: 2026-05-27
area: "db"
crates: []
paths:
  - "rust/cloud-storage/macro_db_client/migrations/20260527232659_drop_email_links_macro_id_unique.sql"
severity: user-facing
source: backfilled
---

# fix(db): drop email_links.macro_id unique index to unblock multi-inbox

[#3599](https://github.com/macro-inc/macro/pull/3599), merged 2026-05-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Multi-inbox stores N email_links per macro_id (macro_id is the user's identity, not the inbox email), but a single-column unique index from migration 20260220183100 still encoded "one inbox per user" and blocked the second INSERT with `email_links_macro_id_uq` before the `(fusionauth_user_id, email_address, provider)` ON CONFLICT clause could run. Drops the index `CONCURRENTLY`. The remaining unique tuple `(fusionauth_user_id, email_address, provider)` (already enforced via the `upsert_link` ON CONFLICT) keeps the table from accepting actual duplicate rows. Existing `fetch_link_by_macro_id` callers continue to work (LIMIT 1) until the companion read-side union task migrates them.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
