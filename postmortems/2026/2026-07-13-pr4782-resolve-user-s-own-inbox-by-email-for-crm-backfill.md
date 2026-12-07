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
source: enriched
---

# fix(crm): resolve user's own inbox by email for CRM backfill

[#4782](https://github.com/macro-inc/macro/pull/4782), merged 2026-07-13.

## Symptom

CRM backfill could populate from the wrong inbox for a team member with more than one connected mailbox.

## Root cause

`fetch_link_by_macro_id` chose the newest link and did not check whether its address matched the member's identity.

## Fix

`links/get.rs` adds a lookup matching both the user ID and the inbox address case-insensitively. `populate_crm_for_user.rs` and `depopulate_crm_for_user.rs` derive the address from the member identity and use the same lookup.

## How it was found

_not recorded_

## Prevention

`crates/email_db_client/src/links/get/test.rs` covers selecting the own inbox over a newer link, case-insensitive matching, and returning none without a match.

## Prior art

None found.
