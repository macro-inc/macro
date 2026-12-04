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
source: backfilled
---

# fix(notif): empty digest and comms data race

[#2493](https://github.com/macro-inc/macro/pull/2493), merged 2026-04-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR fixes a bug where if all deserializations fail for a digest it could send an empty digest.

Then we also fix a data race bug in the comms service which was incorrectly checking for the wrong number of messages when sending an invite notif

- **dont send empty digest**
- **fix race with invite**
- **add tests**
- **rename function**

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
