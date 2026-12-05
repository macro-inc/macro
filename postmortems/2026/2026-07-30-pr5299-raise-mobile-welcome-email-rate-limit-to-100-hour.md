---
pr: 5299
title: "fix(auth): raise mobile welcome email rate limit to 100/hour per IP"
date: 2026-07-30
area: "auth"
crates:
  - "authentication_service"
paths:
  - "services/authentication_service/src/rate_limit_config.rs"
severity: user-facing
source: enriched
---

# fix(auth): raise mobile welcome email rate limit to 100/hour per IP

[#5299](https://github.com/macro-inc/macro/pull/5299), merged 2026-07-30.

## Symptom

Legitimate mobile welcome email requests could be rate-limited when people shared a carrier IP address.

## Root cause

The `mobile_welcome_email` endpoint shared a low per-IP request budget across devices behind carrier NAT.

## Fix

Raise the hourly per-IP budget in `services/authentication_service/src/rate_limit_config.rs`. The existing one-send-per-address claim still applies.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
