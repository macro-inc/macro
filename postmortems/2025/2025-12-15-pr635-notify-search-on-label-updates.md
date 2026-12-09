---
pr: 635
title: "fix(email-service): Notify search on label updates"
date: 2025-12-15
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_db_client/.sqlx/query-8a215a76402a93829ee50f11c6274918254527167114c403836c8f2824adc142.json"
  - "rust/cloud-storage/email_db_client/.sqlx/query-a82ffe9987e55be9eec8188c780cce01f7c42fad5037cb2dd4c98fb29ad4c217.json"
  - "rust/cloud-storage/email_db_client/src/messages/get.rs"
  - "rust/cloud-storage/email_service/src/pubsub/webhook/operations/mod.rs"
  - "rust/cloud-storage/email_service/src/pubsub/webhook/operations/shared.rs"
  - "rust/cloud-storage/email_service/src/pubsub/webhook/operations/update_labels.rs"
  - "rust/cloud-storage/email_service/src/pubsub/webhook/operations/upsert_message.rs"
severity: user-facing
source: enriched
---

# fix(email-service): Notify search on label updates

[#635](https://github.com/macro-inc/macro/pull/635), merged 2025-12-15.

## Symptom

Email search could use stale label data after a message's labels changed.

## Root cause

The webhook notified the search index only when inserting new messages. Label updates can arrive through either `UpsertMessage` or `UpdateLabel`.

## Fix

The webhook's `update_labels.rs` and `upsert_message.rs` call the shared `notify_search` helper after label changes. The upsert path switches to a single-message provider ID lookup and existence check.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
