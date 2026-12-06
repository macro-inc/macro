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
source: enriched
---

# fix(notif): queue payload deserialization

[#1815](https://github.com/macro-inc/macro/pull/1815), merged 2026-03-06.

## Symptom

The push notification queue consumer failed to deserialize event payloads.

## Root cause

The SNS subscription did not enable raw delivery, so the SQS consumer received an SNS envelope around the event.

## Fix

`infra/stacks/notification-service/push.ts` enables `rawMessageDelivery` so the subscription delivers the event body directly to SQS. The tower layer test setup also enables Tokio's test time controls.

## How it was found

_not recorded_

## Prevention

`starvation_detector_does_not_warn_within_grace_period` in `macro_tower_layers/src/test.rs` checks the detector with paused Tokio time.

## Prior art

- [#1805](https://github.com/macro-inc/macro/pull/1805): Earlier fix in the same starvation detector and push notification infrastructure.
