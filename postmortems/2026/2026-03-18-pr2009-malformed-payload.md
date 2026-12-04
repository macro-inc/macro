---
pr: 2009
title: "fix(notifs): malformed payload"
date: 2026-03-18
area: "notifs"
crates: []
paths:
  - "rust/cloud-storage/notification/src/outbound/repository.rs"
  - "rust/cloud-storage/notification/src/outbound/repository/test.rs"
  - "rust/cloud-storage/notification_service/src/api/user_notification.rs"
  - "rust/cloud-storage/notification_service/src/api/user_notification/test.rs"
severity: user-facing
source: enriched
---

# fix(notifs): malformed payload

[#2009](https://github.com/macro-inc/macro/pull/2009), merged 2026-03-18.

## Symptom

Listing notifications failed to deserialize entries written with doubly tagged metadata.

## Root cause

After queueing introduced a serialized `TaggedContent` wrapper, `create_notification` in `notification/src/outbound/repository.rs` stored the wrapper in the metadata column instead of the notification content.

## Fix

Serialize `request.notification.content` when writing metadata. The listing path can then deserialize the stored content using the separate notification type.

## How it was found

_not recorded_

## Prevention

`notification/src/outbound/repository/test.rs` adds `test_create_notification_stores_bare_metadata` to check the raw metadata and typed readback. The `model_notifications` tests add coverage for keeping valid rows when another row is malformed.

## Prior art

- [#1780](https://github.com/macro-inc/macro/pull/1780): addressed malformed notification rows causing list failures.
