---
pr: 2894
title: "fix(analytics): resize observer error reporting too frequently to posthog"
date: 2026-04-27
area: "analytics"
crates: []
paths:
  - "js/app/packages/app/lib/analytics/analytics.ts"
severity: user-facing
source: backfilled
---

# fix(analytics): resize observer error reporting too frequently to posthog

[#2894](https://github.com/macro-inc/macro/pull/2894), merged 2026-04-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This error isn't actually an issue but it posts so frequently that it's flooding our posthog error tracking

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
