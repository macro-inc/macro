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
source: backfilled
---

# fix(search): Don't populate spam/trash email messages

[#1285](https://github.com/macro-inc/macro/pull/1285), merged 2026-02-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Adding checks to both email-service and sps to ensure spam/trash messages don't get populated in OS.

Adding `models_email` dependency to SPS, which it already had as a transitive dependency.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
