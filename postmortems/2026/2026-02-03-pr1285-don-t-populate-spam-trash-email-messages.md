---
pr: 1285
title: "fix(search): Don't populate spam/trash email messages"
date: 2026-02-03
area: "search"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/email_service/src/pubsub/inbox_sync/operations/shared.rs"
  - "rust/cloud-storage/email_service/src/pubsub/inbox_sync/operations/update_labels.rs"
  - "rust/cloud-storage/email_service/src/pubsub/inbox_sync/operations/upsert_message.rs"
  - "rust/cloud-storage/search_processing_service/Cargo.toml"
  - "rust/cloud-storage/search_processing_service/src/process/email/upsert.rs"
severity: user-facing
source: enriched
---

# fix(search): Don't populate spam/trash email messages

[#1285](https://github.com/macro-inc/macro/pull/1285), merged 2026-02-03.

## Symptom

Spam and trash email messages could be indexed in OpenSearch.

## Root cause

`notify_search` always queued an extraction, and the single-message and thread-message
indexing paths accepted messages regardless of their labels.

## Fix

`rust/cloud-storage/email_service/src/pubsub/inbox_sync/operations/shared.rs` now queues
removal for spam or trash. The label-update and upsert handlers pass that state, and
`rust/cloud-storage/search_processing_service/src/process/email/upsert.rs` skips those
messages during indexing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
