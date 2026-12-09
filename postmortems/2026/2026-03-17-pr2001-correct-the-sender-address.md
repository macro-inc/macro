---
pr: 2001
title: "fix(notif): correct the sender address"
date: 2026-03-17
area: "notif"
crates: []
paths:
  - "rust/cloud-storage/notification_service/src/api/user_notification.rs"
  - "rust/cloud-storage/notification_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(notif): correct the sender address

[#2001](https://github.com/macro-inc/macro/pull/2001), merged 2026-03-17.

## Symptom

Notification email used the wrong sender address.

## Root cause

`rust/cloud-storage/notification_service/src/main.rs` passed `config.sender_base_address` to `EmailAdapter::new`.

## Fix

The adapter is initialized with `crate::env::SENDER_ADDRESS`. Separately, `api/user_notification.rs` includes deserialization errors for missing `toEmail` when collecting affected notification IDs.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
