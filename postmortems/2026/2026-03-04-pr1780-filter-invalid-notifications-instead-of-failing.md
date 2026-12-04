---
pr: 1780
title: "fix(notif): filter invalid notifications instead of failing the whole query"
date: 2026-03-04
area: "notif"
crates: []
paths:
  - "rust/cloud-storage/notification/fixtures/user_notifications_with_invalid.sql"
  - "rust/cloud-storage/notification/src/outbound/repository.rs"
  - "rust/cloud-storage/notification/src/outbound/repository/test.rs"
severity: user-facing
source: backfilled
---

# fix(notif): filter invalid notifications instead of failing the whole query

[#1780](https://github.com/macro-inc/macro/pull/1780), merged 2026-03-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **filter out invalid notifications**
- **add tests**

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
