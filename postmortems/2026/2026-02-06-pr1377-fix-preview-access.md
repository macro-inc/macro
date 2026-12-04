---
pr: 1377
title: "fix(notifications): fix preview access"
date: 2026-02-06
area: "notifications"
crates: []
paths:
  - "js/app/packages/notifications/notification-resolvers.ts"
  - "js/app/packages/queries/preview/index.ts"
  - "js/app/packages/queries/preview/preview.ts"
severity: user-facing
source: backfilled
---

# fix(notifications): fix preview access

[#1377](https://github.com/macro-inc/macro/pull/1377), merged 2026-02-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- notifications was trying to use preview query without the query client. now just uses imperitive preview fetch

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
