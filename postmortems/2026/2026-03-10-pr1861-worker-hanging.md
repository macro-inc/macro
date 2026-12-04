---
pr: 1861
title: "fix(notif): worker hanging"
date: 2026-03-10
area: "notif"
crates: []
paths:
  - "rust/cloud-storage/notification/Cargo.toml"
  - "rust/cloud-storage/notification/src/domain/models/queue_message.rs"
  - "rust/cloud-storage/notification/src/domain/service/egress.rs"
  - "rust/cloud-storage/notification/src/domain/service/test.rs"
severity: user-facing
source: enriched
---

# fix(notif): worker hanging

[#1861](https://github.com/macro-inc/macro/pull/1861), merged 2026-03-10.

## Symptom

A stalled delivery could hold up outgoing notifications in the egress worker. Messages whose iOS delivery attempts all failed stayed queued.

## Root cause

The batch delivery in `notification/src/domain/service/egress.rs` had no per-delivery deadline. Queue deletion required a successful delivery.

## Fix

The worker polls deliveries concurrently and limits each to 15 seconds. It also recognizes batches of iOS delivery errors and deletes those queue messages under the new policy.

## How it was found

_not recorded_

## Prevention

`notification/src/domain/service/test.rs` adds poll-and-deliver coverage for timeouts and deletion following iOS delivery failures.

## Prior art

None found.
