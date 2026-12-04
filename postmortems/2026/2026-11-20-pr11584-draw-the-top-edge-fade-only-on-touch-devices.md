---
pr: 11584
title: "fix(search): draw the top edge fade only on touch devices"
date: 2026-11-20
area: "search"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/src/components/app/mobile/MobileEdgeFade.test.tsx"
  - "apps/web/src/components/app/mobile/MobileEdgeFade.tsx"
severity: user-facing
source: backfilled
---

# fix(search): draw the top edge fade only on touch devices

[#11584](https://github.com/macro-inc/macro/pull/11584), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Since the top edge fade lost its iOS-only gate in #11337, it also rendered in desktop split panes. Those panes set the top content inset to their header's height, so Search, Recent, Activity, Folders and the other legacy-layout views drew a surface-colored band under the header that covered the first row (Search's Featured Results heading). The fade now draws only on touch devices, which keeps every phone and tablet fade exactly as it is, and the mobile rule says so.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/mobile/MobileEdgeFade.test.tsx`

## Prior art

_not recorded_
