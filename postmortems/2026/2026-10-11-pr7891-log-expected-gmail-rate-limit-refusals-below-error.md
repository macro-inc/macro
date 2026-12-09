---
pr: 7891
title: "fix(email): log expected Gmail rate-limit refusals below error"
date: 2026-10-11
area: "email"
crates:
  - "email_api_client"
  - "email_service"
paths:
  - "crates/email_api_client/src/domain/service.rs"
  - "crates/email_api_client/src/domain/service/attachments.rs"
  - "crates/email_api_client/src/domain/service/blocklist.rs"
  - "crates/email_api_client/src/domain/service/contacts.rs"
  - "crates/email_api_client/src/domain/service/labels.rs"
  - "crates/email_api_client/src/domain/service/messages.rs"
  - "crates/email_api_client/src/domain/service/send.rs"
  - "crates/email_api_client/src/domain/service/subscription.rs"
  - "crates/email_api_client/src/domain/service/sync.rs"
  - "services/email_service/src/pubsub/backfill/error_handlers.rs"
  - "services/email_service/src/pubsub/gmail_ops/error_handlers.rs"
  - "services/email_service/src/pubsub/inbox_sync/error_handlers.rs"
severity: user-facing
source: enriched
---

# fix(email): log expected Gmail rate-limit refusals below error

[#7891](https://github.com/macro-inc/macro/pull/7891), merged 2026-10-11.

## Symptom

Expected local Gmail rate limiting dominated the email pubsub workers' error and warning logs.

## Root cause

`EmailApiClientServiceImpl` logged all operation errors at a fixed level, and pubsub handlers logged the local refusals again.

## Fix

`email_api_client/src/domain/service.rs` adds `log_operation_error`, which records local limiter refusals at debug and keeps other failures at error. Email pubsub handlers also lower the level for expected Gmail backpressure.

## How it was found

Review of pubsub log volume showed most warnings and errors came from local rate limiting.

## Prevention

No new regression test added.

## Prior art

- [#7887](https://github.com/macro-inc/macro/pull/7887): Adjusted error logging for the contacts-listing operations separately.
