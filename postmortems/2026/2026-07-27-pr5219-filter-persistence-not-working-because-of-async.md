---
pr: 5219
title: "fix(soup): filter persistence not working because of async flag"
date: 2026-07-27
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/features/next-soup/use-soup-filter-persistence.ts"
  - "apps/web/src/features/settings/Admin.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): filter persistence not working because of async flag

[#5219](https://github.com/macro-inc/macro/pull/5219), merged 2026-07-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- This didn't work because the flag was not resolved by the time the initial states were set
- Adds a toggle to the admin panel in settings to enable this feature instead

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
