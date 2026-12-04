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
source: backfilled
---

# fix(email-service): Proper attachment upload retry logic, backfill rate limit tiering

[#720](https://github.com/macro-inc/macro/pull/720), merged 2025-12-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Adding a separate rate limit quota for backfilling emails that is slightly lower than the rate limit quota for normal email operations. This will ensure that normal email operations can still be processed, even while we are backfilling a user's email account. Backfill quota is 13000, normal quota is 14000, gmail's actual limit is 15000.

Adding proper retry logic for attachment uploading during backfill. We attempt to retry the attachment upload like other backfill retry operations.

Tested in dev.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
