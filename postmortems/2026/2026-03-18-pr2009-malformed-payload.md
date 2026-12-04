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
source: backfilled
---

# fix(notifs): malformed payload

[#2009](https://github.com/macro-inc/macro/pull/2009), merged 2026-03-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When adding a queue infront we are forced to serialize payload and cannot rely on compile time inofmration like we previously did.

This meant that the tagged type was making it to the db layer and we forgot to only take out the content, resulting in a doubly tagged notification which would fail to deserialize when listing.

This adds the 1 liner fix then a bunch of tests to assert the correct behaviour


- **fix issue**
- **add tests for issue**
- **add more tests**

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
