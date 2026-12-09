---
pr: 5489
title: "fix(email): skip no-op email_links sync-status updates"
date: 2026-08-07
area: "email"
crates:
  - "email_db_client"
paths:
  - ".sqlx/query-9ffed25f4e006eb1bd06d834743632fc08829762b7105fdadd7268b32a11c19b.json"
  - "crates/email_db_client/src/links/update.rs"
  - "crates/email_db_client/src/links/update/test.rs"
severity: user-facing
source: enriched
---

# fix(email): skip no-op email_links sync-status updates

[#5489](https://github.com/macro-inc/macro/pull/5489), merged 2026-08-07.

## Symptom

A redelivered email link-delete message could block behind the database row lock held by the original deletion.

## Root cause

`update_link_sync_status` updated the row even when `is_sync_active` already had the requested value.

## Fix

Add an `IS DISTINCT FROM` predicate in `email_db_client/src/links/update.rs`. An unchanged status now skips the update.

## How it was found

_not recorded_

## Prevention

`crates/email_db_client/src/links/update/test.rs` adds `update_sync_status_skips_row_when_already_set`.

## Prior art

None found.
