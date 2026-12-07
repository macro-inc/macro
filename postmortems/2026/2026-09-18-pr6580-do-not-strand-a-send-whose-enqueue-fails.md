---
pr: 6580
title: "fix(email): do not strand a send whose enqueue fails"
date: 2026-09-18
area: "email"
crates:
  - "email"
  - "email_scheduled_handler"
paths:
  - ".sqlx/query-06883296c03b75a3130924d987eb0e15e34380c20568181d32b849f4a5a22d2b.json"
  - ".sqlx/query-2386c156456dbaea33ec5071907677174bdfc3048719f1be818c11b6dd7ada01.json"
  - ".sqlx/query-585c7d795c18a43ddb4a3f21007730169d11c72d236658452ab0d3b326d47351.json"
  - ".sqlx/query-be019f365e38f63fd21442137aa0e9c9a034fc115120f37c18145a43ca1598fe.json"
  - ".sqlx/query-c54f9aedb2f87d706edc410248f8879e136513efae3979d59eb795ca3459d538.json"
  - "crates/email/src/domain/ports.rs"
  - "crates/email/src/domain/service/send.rs"
  - "crates/email/src/outbound/email_pg_repo.rs"
  - "crates/email/src/outbound/email_pg_repo/draft.rs"
  - "crates/email/src/outbound/email_pg_repo/test.rs"
  - "crates/email/src/outbound/email_pg_repo/test/send.rs"
  - "services/email_scheduled_handler/src/handler.rs"
  - "services/email_scheduled_handler/src/test.rs"
  - "services/email_scheduled_handler/src/test/fixtures/fetch_pending_scheduled_messages.sql"
severity: user-facing
source: enriched
---

# fix(email): do not strand a send whose enqueue fails

[#6580](https://github.com/macro-inc/macro/pull/6580), merged 2026-09-18.

## Symptom

A send could make the draft disappear without delivering the email if queue submission failed.

## Root cause

`send_message_impl` committed the message as a non-draft and added a pending scheduled row before enqueueing it. Delivery depended on the queue entry.

## Fix

The send path in `crates/email/src/domain/service/send.rs` reverts the unsent message to a draft on enqueue failure. The repository removes the pending row and recomputes thread metadata while preserving a message the worker already delivered.

## How it was found

_not recorded_

## Prevention

`crates/email/src/outbound/email_pg_repo/test/send.rs` covers send compensation, and `services/email_scheduled_handler/src/test.rs` updates scheduled-worker coverage.

## Prior art

None found.
