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
source: enriched
---

# fix ios notification body for attachment-only channel messages

[#3140](https://github.com/macro-inc/macro/pull/3140), merged 2026-05-08.

## Symptom

An iOS push for an attachment-only channel message did not show that the message
contained attachments.

## Root cause

Channel notification dispatch did not carry attachment presence, so title
implementations derived their bodies solely from message text.

## Fix

`rust/cloud-storage/comms_service/src/api/channels/post_message.rs` sends an attachment
flag through notification dispatch.
`rust/cloud-storage/model_notifications/src/metadata.rs` uses the flag for an attachment
placeholder when message text is empty and skips the flag in serialized metadata.

## How it was found

_not recorded_

## Prevention

The fixtures in `rust/cloud-storage/comms_service/src/notification/test.rs` and
`rust/cloud-storage/notification_service/src/api/user_notification/test.rs` supply the
new flag while preserving dispatch and serialization checks.

## Prior art

None found.
