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
source: backfilled
---

# fix(email-service): Notify search on label updates

[#635](https://github.com/macro-inc/macro/pull/635), merged 2025-12-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Originally we were only planning on using email search for content matches, so we only notified search when new messages were added to the database. Now we also include label information in opensearch. So we need to notify search whenever there is a label change to a message.

Sometimes gmail notifies us of label changes through an `UpsertMessage` notification, and sometimes through an `UpdateLabel` notification. We now notify search if either event happens for a message.

Also did some refactoring of upsert message code. Back in the day we were handling multiple email message updates in a single pubsub message. Now we only handle one email message update per message, so the logic can be simplified.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
