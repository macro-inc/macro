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
source: backfilled
---

# fix(notification): drop rate-limited queue messages

[#5201](https://github.com/macro-inc/macro/pull/5201), merged 2026-07-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Stops the notification service from retrying to deliver rate limited notifications.
Rate limited notifications are a terminal failure and remove the message from the queue

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
