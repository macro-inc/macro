---
pr: 9358
title: "fix(email): stop bulk Gmail deletes from queuing on one CRM cleanup row"
date: 2026-11-02
area: "email"
crates:
  - "email_db_client"
  - "email_service"
paths:
  - ".sqlx/query-368f362bd133f3dbea094757d24e04056011bc04e76c956e94b4badeec59edc5.json"
  - ".sqlx/query-5ebe5411562b9d4546a7969f4858a1469d0e25e2e314554c8815fb9bd3dfdadc.json"
  - ".sqlx/query-86d25242758f7528bbad456f87df54a16205fe23ae743e66194733ea3cb80910.json"
  - ".sqlx/query-aabd840d29381ccb28f16a1162e0d67add00264fbb31bb36c6e3744a5fdd2f18.json"
  - ".sqlx/query-b839d9a95009e4026efb41d9b6fb05688bf715ca65d03afd58d214d0fd8e56f0.json"
  - "crates/email_db_client/src/crm_cleanup/candidates.rs"
  - "crates/email_db_client/src/messages/delete.rs"
  - "services/email_service/src/pubsub/inbox_sync/operations/delete_message.rs"
severity: user-facing
source: backfilled
---

# fix(email): stop bulk Gmail deletes from queuing on one CRM cleanup row

[#9358](https://github.com/macro-inc/macro/pull/9358), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

When a Gmail mailbox permanently deletes many messages, inbox sync runs one delete transaction per message. Since #8386, each transaction upserted the message's `crm_cleanup_candidates` `(link_id, contact_email)` rows first and held those row locks through the message delete and the thread recompute. Deletes of mail that shares a contact, such as a bulk delete of one sender's mail, then ran one at a time and deadlocked with each other. In production, about 120 Postgres connections waited on these locks, deletes took up to two minutes, and the upsert failed with `deadlock detected` 237 times in under two hours.

A local benchmark of 300 concurrent deletes for one mailbox (120 workers, ~3 ms round trips) reproduces this on `main`: about 300 s and 640 deadlocks. With this change it takes 1.3 s with none.

MACRO-4547

## Fix

- `delete_message` (inbox sync) upserts the candidates as the last statement before commit, still in the same transaction, so a delete holds a candidate row only while it commits.
- `insert_candidates` writes rows in email order, so deletes that share contacts lock them in the same order.
- `delete_message_in_thread` locks the thread row after deleting the message. The shared candidate row used to be what made deletes of the last messages in a thread wait for each other; without a thread lock, each could see the other's message and leave the emptied thread behind.
- `reconcile_deferred_deletion` reads its recipients before the delete and upserts them last through `insert_candidates`, so every delete locks the message, then the thread, then candidate rows.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
