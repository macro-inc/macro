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
source: enriched
---

# fix(email): stop bulk Gmail deletes from queuing on one CRM cleanup row

[#9358](https://github.com/macro-inc/macro/pull/9358), merged 2026-11-02.

## Symptom

Bulk Gmail deletes sharing contacts could serialize and deadlock. A 300-delete local benchmark took about 300 seconds and recorded 640 deadlocks.

## Root cause

Each message transaction locked CRM cleanup candidate rows before deleting the message and recomputing the thread. Candidate lock order could differ between transactions.

## Fix

Insert cleanup candidates last and order them consistently in `crm_cleanup/candidates.rs`. Lock the affected thread when recomputing or removing it, and use the same lock order for deferred deletes.

## How it was found

A local concurrent-delete benchmark reproduced the lock contention and deadlocks.

## Prevention

No new regression test added.

## Prior art

None found.
