---
pr: 1249
title: "fix(email-service): Always call /seen endpoint when opening thread"
date: 2026-01-29
area: "email-service"
crates: []
paths:
  - "js/app/packages/notifications/components/DebouncedNotificationReadMarker.tsx"
severity: user-facing
source: backfilled
---

# fix(email-service): Always call /seen endpoint when opening thread

[#1249](https://github.com/macro-inc/macro/pull/1249), merged 2026-01-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Always call the endpoint, even if the thread has already been seen, as the endpoint tracks opens for `last_viewed`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
