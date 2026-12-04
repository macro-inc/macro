---
pr: 4782
title: "fix(crm): resolve user's own inbox by email for CRM backfill"
date: 2026-07-13
area: "crm"
crates:
  - "email_db_client"
  - "email_service"
paths:
  - ".sqlx/query-286734198c1d9f78365847be644b9172a73b4d0a9c2f95dd053dc948647fc2ff.json"
  - "crates/email_db_client/src/links/get.rs"
  - "crates/email_db_client/src/links/get/test.rs"
  - "services/email_service/src/pubsub/backfill/depopulate_crm_for_user.rs"
  - "services/email_service/src/pubsub/backfill/populate_crm_for_user.rs"
severity: user-facing
source: backfilled
---

# fix(crm): resolve user's own inbox by email for CRM backfill

[#4782](https://github.com/macro-inc/macro/pull/4782), merged 2026-07-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When CRM is enabled for a team, each member gets a `PopulateCrmForUser` backfill job carrying only their `macro_id`. The consumer resolved that member's email link via `fetch_link_by_macro_id`, which returns the **newest** link on the macro_id (`ORDER BY created_at DESC LIMIT 1`). For a user with more than one connected inbox, this seeded the CRM from an arbitrary account — whichever happened to be linked most recently — rather than the user's own mailbox.

This change resolves the link whose `email_address` equals the email embedded in the `macro_id` (`macro|<email>`), so backfill always uses the user's own inbox.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
