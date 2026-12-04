---
pr: 5547
title: "fix desktop app login"
date: 2026-08-10
area: "unknown"
crates:
  - "authentication_service"
paths:
  - "services/authentication_service/src/api/login/sso.rs"
severity: user-facing
source: backfilled
---

# fix desktop app login

[#5547](https://github.com/macro-inc/macro/pull/5547), merged 2026-08-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The frontend now uses /welcome as the original_url which is not allowed by the existing login handler. This fixes the gap

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
