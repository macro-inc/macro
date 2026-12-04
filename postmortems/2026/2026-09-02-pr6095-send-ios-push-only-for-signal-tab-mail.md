---
pr: 6095
title: "fix(email): send iOS push only for Signal-tab mail"
date: 2026-09-02
area: "email"
crates:
  - "email_service"
paths:
  - "services/email_service/src/pubsub/inbox_sync/operations/upsert_message.rs"
  - "services/email_service/src/pubsub/inbox_sync/operations/upsert_message/test.rs"
severity: user-facing
source: enriched
---

# fix(email): send iOS push only for Signal-tab mail

[#6095](https://github.com/macro-inc/macro/pull/6095), merged 2026-09-02.

## Symptom

Staff received iOS lock-screen alerts for ordinary inbox messages outside the Signal tab.

## Root cause

`send_notifications` attached APNs to staff inbox notifications without distinguishing which threads matched Signal.

## Fix

`services/email_service/src/pubsub/inbox_sync/operations/upsert_message.rs` tags eligible messages as Signal or staff inbox. Signal uses the importance and sharing predicates, and only staff Signal notifications include APNs.

## How it was found

_not recorded_

## Prevention

`upsert_message/test.rs` updates the filter assertion to verify that Signal requires importance and an unshared thread.

## Prior art

None found.
