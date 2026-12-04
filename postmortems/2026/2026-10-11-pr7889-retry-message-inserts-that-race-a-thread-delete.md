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
source: backfilled
---

# fix(email): retry message inserts that race a thread delete

[#7889](https://github.com/macro-inc/macro/pull/7889), merged 2026-10-11.

## Symptom

_not recorded_

## Root cause

`upsert_message` looks up the message's thread. If the thread exists, it inserts just this message into that thread. Meanwhile, a concurrent `delete_message` for the thread's last message calls `delete_thread_if_empty`, which removes the thread row. The insert then fails on the thread FK.

`process_and_insert_message` already classified insert failures as `Retryable`. But the existing-thread call site re-wrapped them as `NonRetryable`, so the SQS message was deleted. The sibling whole-thread path, `fetch_and_insert_thread`, already treats insert failures as retryable.

This change makes the call site propagate the helper's `ProcessingError` unchanged with `?`. On redelivery the thread lookup finds nothing, so the whole-thread fetch path runs and stores the message. Retries stay bounded by the queue's `maxReceiveCount` of 3, followed by the DLQ (`infra/stacks/email-service`). Deterministic insert failures, such as the rare NUL-byte UTF8 errors, now reach the DLQ instead of being silently deleted. `process_and_insert_message` now takes the pool rather than the whole `PubSubContext`, so it can be tested.

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- New DB test `inserting_into_a_concurrently_deleted_thread_is_retryable` creates a link and a thread, deletes the thread as the concurrent delete would, then calls `process_and_insert_message`. It asserts the insert fails as `Retryable` on `email_messages_thread_id_fkey`. With the helper's classification flipped to `NonRetryable`, the test fails with that same FK error. The call site has no test of its own; it now only propagates the helper's error with `?`.
- `cargo test -p email_service --lib inbox_sync`: 38 passed, run against a local Postgres migrated to `origin/main`.
- `just check`: OK.


<div><a href="https://cursor.com/agents/bc-ef68644a-b987-5851-a08c-841d4bec97da?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-ef68644a-b987-5851-a08c-841d4bec97da&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
