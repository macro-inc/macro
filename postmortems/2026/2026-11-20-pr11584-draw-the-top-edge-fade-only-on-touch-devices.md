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
source: enriched
---

# fix(search): draw the top edge fade only on touch devices

[#11584](https://github.com/macro-inc/macro/pull/11584), merged 2026-11-20.

## Symptom

Desktop views such as Search and Recent could draw a surface-colored band below the
split header that covered the first row.

## Root cause

After removal of the iOS-only gate, `MobileEdgeFade` interpreted desktop's normal
header-height inset as space for the fade.

## Fix

`apps/web/src/components/app/mobile/MobileEdgeFade.tsx` only renders the top edge fade
on touch devices. Desktop headers no longer produce the overlay.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/mobile/MobileEdgeFade.test.tsx` covers touch outside native
iOS and desktop header insets.

## Prior art

- [#11337](https://github.com/macro-inc/macro/pull/11337): Removes the earlier iOS-only fade gate.
