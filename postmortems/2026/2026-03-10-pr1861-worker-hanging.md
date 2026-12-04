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
source: backfilled
---

# fix(notif): worker hanging

[#1861](https://github.com/macro-inc/macro/pull/1861), merged 2026-03-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This pr most likely fixes a scenario where the egress worker could hang on an async task preventing it from processing outgoing messages.

We also delete messages from the queue where all the ios notifications fail. This is a temporary measure as we already fixed the queue deserialization issue.

There are unit tests for the changed behaviour

- **poll messages concurrently with timeout**
- **add tests**

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
