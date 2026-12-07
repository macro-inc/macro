---
pr: 3599
title: "fix(db): drop email_links.macro_id unique index to unblock multi-inbox"
date: 2026-05-27
area: "db"
crates: []
paths:
  - "rust/cloud-storage/macro_db_client/migrations/20260527232659_drop_email_links_macro_id_unique.sql"
severity: user-facing
source: enriched
---

# fix(db): drop email_links.macro_id unique index to unblock multi-inbox

[#3599](https://github.com/macro-inc/macro/pull/3599), merged 2026-05-27.

## Symptom

Linking a second inbox failed on insert with an `email_links_macro_id_uq` uniqueness violation.

## Root cause

A single-column unique index enforced one link per `macro_id` before `upsert_link` could apply its conflict target for a specific inbox identity.

## Fix

`20260527232659_drop_email_links_macro_id_unique.sql` drops the index concurrently. The existing unique tuple on `fusionauth_user_id`, `email_address`, and `provider` continues to prevent duplicate links.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
