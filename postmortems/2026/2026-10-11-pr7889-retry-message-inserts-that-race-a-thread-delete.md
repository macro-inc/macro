---
pr: 7889
title: "fix(email): retry message inserts that race a thread delete"
date: 2026-10-11
area: "email"
crates:
  - "email_service"
paths:
  - "services/email_service/src/pubsub/inbox_sync/operations/upsert_message.rs"
  - "services/email_service/src/pubsub/inbox_sync/operations/upsert_message/test.rs"
severity: user-facing
source: enriched
---

# fix(email): retry message inserts that race a thread delete

[#7889](https://github.com/macro-inc/macro/pull/7889), merged 2026-10-11.

## Symptom

Inbox sync dropped some incoming emails when their message insert raced a thread delete.

## Root cause

The insert could reference a thread deleted after lookup. `upsert_message.rs` classified the resulting database error as non-retryable.

## Fix

`services/email_service/src/pubsub/inbox_sync/operations/upsert_message.rs` classifies the thread foreign-key failure as retryable. A later delivery can resolve the thread again instead of losing the message.

## How it was found

Production error spans showed thread foreign-key failures, including a trace with a delete immediately before the failed insert.

## Prevention

`upsert_message/test.rs` adds `inserting_into_a_concurrently_deleted_thread_is_retryable`.

## Prior art

None found.
