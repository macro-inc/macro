---
pr: 687
title: "fix(email-service): Make email signature optional in /links endpoint"
date: 2025-12-17
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/api/email/links/list.rs"
severity: user-facing
source: backfilled
---

# fix(email-service): Make email signature optional in /links endpoint

[#687](https://github.com/macro-inc/macro/pull/687), merged 2025-12-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Only include gmail signature if query param is set. Most of the time we don't need it, and the call to gmail api to get it is slow. We can't store it in the database as gmail doesn't have a mechanism to notify us of when it changes. So we have to fetch it every time.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
