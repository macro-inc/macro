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
source: backfilled
---

# fix(notification): redact payloads from error logs

[#5425](https://github.com/macro-inc/macro/pull/5425), merged 2026-08-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Remove raw SQS, Redis, and Postgres notification payloads from deserialization logs.
- Keep parsing errors and payload lengths as safe diagnostics.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
