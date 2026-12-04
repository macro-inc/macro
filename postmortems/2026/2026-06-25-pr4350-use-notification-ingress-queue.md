---
pr: 4350
title: "fix(queue): use notification ingress queue"
date: 2026-06-25
area: "queue"
crates: []
paths:
  - "rust/cloud-storage/ai_tools/src/build_context.rs"
  - "rust/cloud-storage/authentication_service/src/main.rs"
  - "rust/cloud-storage/document_cognition_service/src/main.rs"
  - "rust/cloud-storage/document_storage_service/src/main.rs"
  - "rust/cloud-storage/email_service/src/bin/pubsub_workers/pubsub_workers.rs"
  - "rust/cloud-storage/scheduled_action/src/bins/service.rs"
severity: user-facing
source: enriched
---

# fix(queue): use notification ingress queue

[#4350](https://github.com/macro-inc/macro/pull/4350), merged 2026-06-25.

## Symptom

Notification producers used the wrong queue.

## Root cause

The affected services constructed `NotificationQueue`, which used the wrong environment variable for the ingress destination.

## Fix

`ai_tools/src/build_context.rs` and service `main.rs` entry points switch to `NotificationIngressQueue`. Producers now select the configured ingress queue.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
