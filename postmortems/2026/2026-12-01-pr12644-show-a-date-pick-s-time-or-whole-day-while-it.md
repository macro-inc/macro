---
pr: 12644
title: "fix(tasks): show a date pick's time or whole day while it saves"
date: 2026-12-01
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/core/Root.test.tsx"
  - "apps/web/src/features/property/utils/transforms.ts"
severity: user-facing
source: backfilled
---

# fix(tasks): show a date pick's time or whole day while it saves

[#12644](https://github.com/macro-inc/macro/pull/12644), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A property pill shows the picked value until its save lands, but for a date `withApiValues` took only the new value and kept the property's old `hasTime`. After Remove time, the pill read the new midnight as a time ("Dec 6, 12am") for as long as the cache took to apply the write, and after Add time it briefly showed the day alone. The shown date now takes the pick's `hasTime`, leaving it out for a whole day as the server converter does, and Root's test holds a save and checks both directions.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/core/Root.test.tsx`

## Prior art

_not recorded_
