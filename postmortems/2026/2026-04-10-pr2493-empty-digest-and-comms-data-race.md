---
pr: 2493
title: "fix(notif): empty digest and comms data race"
date: 2026-04-10
area: "notif"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/context.rs"
  - "rust/cloud-storage/authentication_service/src/main.rs"
  - "rust/cloud-storage/comms_db_client/.sqlx/query-6be5aa69eb2f953dcefeebec85994f26d25cc170a7ae1eaca2e73ef0581605e4.json"
  - "rust/cloud-storage/comms_db_client/src/messages/get_count.rs"
  - "rust/cloud-storage/comms_db_client/src/messages/get_count/test.rs"
  - "rust/cloud-storage/comms_service/src/api/context.rs"
  - "rust/cloud-storage/comms_service/src/notification.rs"
  - "rust/cloud-storage/comms_service/src/notification/test.rs"
  - "rust/cloud-storage/document_cognition_service/src/api/context/mod.rs"
  - "rust/cloud-storage/document_cognition_service/src/api/context/test.rs"
  - "rust/cloud-storage/document_cognition_service/src/main.rs"
  - "rust/cloud-storage/document_storage_service/src/api/context.rs"
  - "rust/cloud-storage/document_storage_service/src/main.rs"
  - "rust/cloud-storage/email_formatting/src/lib.rs"
  - "rust/cloud-storage/email_service/src/bin/pubsub_workers/pubsub_workers.rs"
  - "rust/cloud-storage/email_service/src/pubsub/context.rs"
  - "rust/cloud-storage/notification/src/outbound/digest_batcher.rs"
  - "rust/cloud-storage/notification/src/outbound/queue.rs"
  - "rust/cloud-storage/notification_service/src/main.rs"
  - "rust/cloud-storage/properties_service/src/api/context.rs"
severity: user-facing
source: enriched
---

# fix(notif): empty digest and comms data race

[#2493](https://github.com/macro-inc/macro/pull/2493), merged 2026-04-10.

## Symptom

Digest processing could send an empty notification when all entries failed to deserialize. Channel invite notifications also used an incorrect message count.

## Root cause

The digest did not guard against losing every entry at deserialization. The channel message lookup used existence-style logic capped at one where the invite path needed the real count.

## Fix

Skip sending when the decoded digest is empty. Rename the comms lookup to `get_channel_message_count` and remove the cap so invite logic can use the actual total. The changes also share the `SqsQueue` adapter.

## How it was found

_not recorded_

## Prevention

Tests in `comms_db_client/src/messages/get_count/test.rs` check empty and one-message channels, counts above one, and inclusion of deleted messages. The diff also adds invite notification tests in `comms_service/src/notification/test.rs`.

## Prior art

None found.
