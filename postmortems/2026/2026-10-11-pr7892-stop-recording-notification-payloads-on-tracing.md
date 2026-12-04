---
pr: 7892
title: "fix(notification): stop recording notification payloads on tracing spans"
date: 2026-10-11
area: "notification"
crates:
  - "notification"
  - "notification_service"
paths:
  - "crates/notification/src/domain/models/queue_message.rs"
  - "crates/notification/src/domain/service/egress.rs"
  - "services/notification_service/src/api/user_notification.rs"
severity: user-facing
source: enriched
---

# fix(notification): stop recording notification payloads on tracing spans

[#7892](https://github.com/macro-inc/macro/pull/7892), merged 2026-10-11.

## Symptom

Notification spans sometimes exceeded the tracing export size limit. Logs and spans could also contain full notification payloads.

## Root cause

`deliver_notification` automatically captured its `QueueMessage`, and notification error instrumentation could capture payload-bearing arguments.

## Fix

Use `skip_all` and report only `message_type` for the delivery span in `egress.rs`. Skip the notification row and retain its ID in `user_notification.rs`.

## How it was found

Tracing export errors reported batches larger than the 4 MB limit, and inspection found payloads in logs and span fields.

## Prevention

No new regression test added.

## Prior art

None found.
