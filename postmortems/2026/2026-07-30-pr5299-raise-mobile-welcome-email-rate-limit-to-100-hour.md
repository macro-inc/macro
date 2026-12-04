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
source: backfilled
---

# fix(auth): raise mobile welcome email rate limit to 100/hour per IP

[#5299](https://github.com/macro-inc/macro/pull/5299), merged 2026-07-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Increased the rate limit for the `mobile_welcome_email` endpoint from 5 attempts per hour to 100 attempts per hour per IP address.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
