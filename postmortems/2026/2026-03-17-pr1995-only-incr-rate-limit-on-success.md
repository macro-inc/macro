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
source: enriched
---

# fix(notif): only incr rate limit on success

[#1995](https://github.com/macro-inc/macro/pull/1995), merged 2026-03-17.

## Symptom

A failed notification email send could consume part of the rate limit.

## Root cause

`egress.rs` called `RateLimitPort::check_and_increment` before attempting the email send.

## Fix

`RateLimitPort` separates `check` and `increment`. The egress service checks the limit before sending and increments after success, with corresponding changes to the Redis and sandbox adapters.

## How it was found

_not recorded_

## Prevention

`notification/src/domain/service/test.rs` updates `MockRateLimiter` to exercise the split `check` and `increment` interface.

## Prior art

None found.
