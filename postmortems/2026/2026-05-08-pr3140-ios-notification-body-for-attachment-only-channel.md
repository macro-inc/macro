---
pr: 3140
title: "fix ios notification body for attachment-only channel messages"
date: 2026-05-08
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/comms_service/src/api/channels/post_message.rs"
  - "rust/cloud-storage/comms_service/src/notification.rs"
  - "rust/cloud-storage/comms_service/src/notification/test.rs"
  - "rust/cloud-storage/model_notifications/src/metadata.rs"
  - "rust/cloud-storage/notification_sandbox/src/main.rs"
  - "rust/cloud-storage/notification_service/src/api/user_notification/test.rs"
  - "rust/rust-toolchain.toml"
severity: user-facing
source: backfilled
---

# fix ios notification body for attachment-only channel messages

[#3140](https://github.com/macro-inc/macro/pull/3140), merged 2026-05-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR adds support for `[attached items]` display inside ios push notification bodies

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
