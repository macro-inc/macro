---
pr: 1815
title: "fix(notif): queue payload deserialization"
date: 2026-03-06
area: "notif"
crates: []
paths:
  - "infra/stacks/notification-service/push.ts"
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/macro_tower_layers/Cargo.toml"
  - "rust/cloud-storage/macro_tower_layers/src/test.rs"
severity: user-facing
source: backfilled
---

# fix(notif): queue payload deserialization

[#1815](https://github.com/macro-inc/macro/pull/1815), merged 2026-03-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Add a test for the starvation detections
Fix the queue payload deserialization

- **add tests**
- **fix sqs payload**

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
