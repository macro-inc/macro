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
source: backfilled
---

# fix(email): skip no-op email_links sync-status updates

[#5489](https://github.com/macro-inc/macro/pull/5489), merged 2026-08-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

update_link_sync_status now guards with IS DISTINCT FROM so a redelivered link-delete message returns immediately instead of blocking on the row lock held by the first delivery's cascading DELETE FROM email_links.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
