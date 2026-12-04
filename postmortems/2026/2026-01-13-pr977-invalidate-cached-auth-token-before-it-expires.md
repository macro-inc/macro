---
pr: 977
title: "fix: invalidate cached auth token before it expires"
date: 2026-01-13
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/Provider.tsx"
severity: user-facing
source: backfilled
---

# fix: invalidate cached auth token before it expires

[#977](https://github.com/macro-inc/macro/pull/977), merged 2026-01-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

we also need to add retry logic to the soup/channels calls which is why they were never loading data after a 401 for jwt expiry but this should fix things by preventing the expiry from happening in the first place

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
