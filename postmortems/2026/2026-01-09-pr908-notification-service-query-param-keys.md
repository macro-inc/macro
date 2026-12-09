---
pr: 908
title: "fix notification service query param keys"
date: 2026-01-09
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/notification_service/src/notification/send/push/generate.rs"
severity: user-facing
source: enriched
---

# fix notification service query param keys

[#908](https://github.com/macro-inc/macro/pull/908), merged 2026-01-09.

## Symptom

Channel push links used the wrong keys for their message and thread targets.

## Root cause

`generate_apns_notification` in `notification/send/push/generate.rs` built channel URLs with `message_id` and `thread_id`.

## Fix

The generator uses `channel_message_id` and `channel_thread_id` in the affected notification links. The resulting URLs carry the target under the channel-specific parameter names.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
