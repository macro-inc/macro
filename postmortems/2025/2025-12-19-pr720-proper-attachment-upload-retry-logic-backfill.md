---
pr: 720
title: "fix(email-service): Proper attachment upload retry logic, backfill rate limit tiering"
date: 2025-12-19
area: "email-service"
crates: []
paths:
  - "infra/stacks/email-service/Pulumi.dev.yaml"
  - "infra/stacks/email-service/Pulumi.prod.yaml"
  - "infra/stacks/email-service/index.ts"
  - "rust/cloud-storage/email_service/src/api/email/attachments/get_document_id.rs"
  - "rust/cloud-storage/email_service/src/config.rs"
  - "rust/cloud-storage/email_service/src/main.rs"
  - "rust/cloud-storage/email_service/src/pubsub/backfill/backfill_attachment.rs"
  - "rust/cloud-storage/email_service/src/pubsub/backfill/backfill_message.rs"
  - "rust/cloud-storage/email_service/src/pubsub/backfill/backfill_thread.rs"
  - "rust/cloud-storage/email_service/src/pubsub/backfill/error_handlers.rs"
  - "rust/cloud-storage/email_service/src/pubsub/backfill/init.rs"
  - "rust/cloud-storage/email_service/src/pubsub/backfill/list_threads.rs"
  - "rust/cloud-storage/email_service/src/pubsub/inbox_sync/operations/gmail_message.rs"
  - "rust/cloud-storage/email_service/src/pubsub/inbox_sync/process.rs"
  - "rust/cloud-storage/email_service/src/pubsub/util.rs"
  - "rust/cloud-storage/email_service/src/util/redis/mod.rs"
  - "rust/cloud-storage/email_service/src/util/redis/rate_limit.rs"
  - "rust/cloud-storage/email_service/src/util/upload_attachment.rs"
severity: user-facing
source: enriched
---

# fix(email-service): Proper attachment upload retry logic, backfill rate limit tiering

[#720](https://github.com/macro-inc/macro/pull/720), merged 2025-12-19.

## Symptom

Email backfill could consume quota needed by normal email operations. A failed attachment upload during backfill did not use the other backfill retry paths.

## Root cause

The backfill configuration had no lower request ceiling. Attachment upload errors were not passed through the backfill retry handling.

## Fix

Added `REDIS_RATE_LIMIT_REQS_BACKFILL` with a 13,000-request limit so regular operations have quota headroom. Added a typed `UploadAttachmentError` and routed attachment upload failures through backfill error handling.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#483](https://github.com/macro-inc/macro/pull/483): Fixed other failures in the shared email attachment upload path.
