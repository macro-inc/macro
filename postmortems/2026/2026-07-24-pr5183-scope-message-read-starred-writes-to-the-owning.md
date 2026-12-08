---
pr: 5183
title: "fix(email): scope message read/starred writes to the owning inbox"
date: 2026-07-24
area: "email"
crates:
  - "email_db_client"
  - "email_service"
paths:
  - ".sqlx/query-0df754458a7a7e50fd7cdc9a66f170bd25959079efaf0bb0c916acae2234f90d.json"
  - ".sqlx/query-714f0e8d34476dcc43f7ee64ea1a429f9420fe1403f56b6c472640efd43451ce.json"
  - ".sqlx/query-b4dee63c4a43a3451a781ef80fcc67300c2f673a0f7a7f6497690bb3adc8f06c.json"
  - ".sqlx/query-b953e348e90811fb7c465644244fbbe6e85359ff6537ee78f3cd995c4f2d0d5d.json"
  - ".sqlx/query-e2100096a00a83acde37202e2bf4671f9cb011e78f79828f204b770f56202164.json"
  - ".sqlx/query-ff775ebda62e79f83385d44e4cf96680f8a5d43da78cd53fbd0b19eb56bb10ce.json"
  - "crates/email_db_client/fixtures/message_read_status.sql"
  - "crates/email_db_client/src/messages/test.rs"
  - "crates/email_db_client/src/messages/update.rs"
  - "services/email_service/src/api/email/messages/labels.rs"
  - "services/email_service/src/api/email/threads/seen.rs"
  - "services/email_service/src/pubsub/gmail_ops/operations/modify_message_labels.rs"
  - "services/email_service/src/pubsub/inbox_sync/operations/update_labels.rs"
severity: user-facing
source: enriched
---

# fix(email): scope message read/starred writes to the owning inbox

[#5183](https://github.com/macro-inc/macro/pull/5183), merged 2026-07-24.

## Symptom

Threads in shared or delegated inboxes could stay unread or revert to unread after opening.

## Root cause

Read and starred writes in `messages/update.rs` filtered by the acting user's FusionAuth ID, which could differ from the owning mailbox ID. A later metadata recompute reused stale message flags.

## Fix

Scope message updates to the mailbox's `link_id` and surface unexpected zero-row read updates. Update the thread flag in the seen handler even if its unread labels are already gone.

## How it was found

_not recorded_

## Prevention

Add message update coverage for mailbox scoping in `crates/email_db_client/src/messages/test.rs`.

## Prior art

- [#5073](https://github.com/macro-inc/macro/pull/5073): applied mailbox-link scoping to an email message lookup.
