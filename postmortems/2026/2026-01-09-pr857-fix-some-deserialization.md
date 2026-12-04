---
pr: 857
title: "fix(notification): fix some deserialization"
date: 2026-01-09
area: "notification"
crates: []
paths:
  - "infra/stacks/notification-service/index.ts"
  - "rust/cloud-storage/model_notifications/src/lib.rs"
  - "rust/cloud-storage/model_notifications/src/metadata.rs"
  - "rust/cloud-storage/model_notifications/src/raw.rs"
severity: user-facing
source: enriched
---

# fix(notification): fix some deserialization

[#857](https://github.com/macro-inc/macro/pull/857), merged 2026-01-09.

## Symptom

Some channel notification metadata could not be deserialized.

## Root cause

`metadata.rs` only accepted snake-case enum names for channel visibility, leaving other serialized forms unsupported.

## Fix

Switch the enum to camel case and add aliases for the legacy spelling variants in `metadata.rs`. Add error instrumentation to notification event parsing and raw notification conversions in `lib.rs` and `raw.rs`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#836](https://github.com/macro-inc/macro/pull/836): an earlier fix in the notification deserialization code.
