---
pr: 5201
title: "fix(notification): drop rate-limited queue messages"
date: 2026-07-27
area: "notification"
crates:
  - "ai_tools"
  - "notification"
paths:
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/notification/src/domain/ports.rs"
  - "crates/notification/src/domain/service/device/test.rs"
  - "crates/notification/src/domain/service/egress.rs"
  - "crates/notification/src/domain/service/test.rs"
  - "crates/notification/src/outbound/queue.rs"
  - "tooling/notification_sandbox/src/adapters/mpsc_queue.rs"
severity: user-facing
source: enriched
---

# fix(notification): drop rate-limited queue messages

[#5201](https://github.com/macro-inc/macro/pull/5201), merged 2026-07-27.

## Symptom

Rate-limited notifications remained in the queue and were retried.

## Root cause

The notification egress service treated a delivery rate limit as retryable by delaying its queue message.

## Fix

Treat rate-limit rejection as terminal in `notification/src/domain/service/egress.rs` and delete the message. Remove the unused delay operation from `NotificationQueue` and its adapters.

## How it was found

_not recorded_

## Prevention

`crates/notification/src/domain/service/test.rs` adds `test_poll_and_deliver_deletes_rate_limited_message`.

## Prior art

None found.
