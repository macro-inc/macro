---
pr: 1995
title: "fix(notif): only incr rate limit on success"
date: 2026-03-17
area: "notif"
crates: []
paths:
  - "rust/cloud-storage/notification/src/domain/ports.rs"
  - "rust/cloud-storage/notification/src/domain/service/egress.rs"
  - "rust/cloud-storage/notification/src/domain/service/test.rs"
  - "rust/cloud-storage/notification/src/outbound/rate_limit.rs"
  - "rust/cloud-storage/notification_sandbox/src/adapters/noop_rate_limiter.rs"
severity: user-facing
source: backfilled
---

# fix(notif): only incr rate limit on success

[#1995](https://github.com/macro-inc/macro/pull/1995), merged 2026-03-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes an issue where the rate limit could increase if the SES failed to send

Tests are adjusted accordingly

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
