---
pr: 5425
title: "fix(notification): redact payloads from error logs"
date: 2026-08-05
area: "notification"
crates:
  - "notification"
paths:
  - "crates/notification/src/inbound/notification_events_listener.rs"
  - "crates/notification/src/outbound/digest_batcher.rs"
  - "crates/notification/src/outbound/queue.rs"
severity: user-facing
source: enriched
---

# fix(notification): redact payloads from error logs

[#5425](https://github.com/macro-inc/macro/pull/5425), merged 2026-08-05.

## Symptom

Notification deserialization failures could log full message payloads.

## Root cause

The database listener, Redis batcher, and SQS queue adapters included the raw payload in their parse-error logs.

## Fix

`notification_events_listener.rs`, `digest_batcher.rs`, and `queue.rs` log payload length instead. The parsing error remains available for diagnosis.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
