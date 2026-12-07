---
pr: 2247
title: "fix[mobile]: correct toast sizing"
date: 2026-03-30
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/component/Toast/Toast.tsx"
  - "js/app/packages/core/component/Toast/ToastRegion.tsx"
severity: user-facing
source: enriched
---

# fix[mobile]: correct toast sizing

[#2247](https://github.com/macro-inc/macro/pull/2247), merged 2026-03-30.

## Symptom

Toast sizing and bottom spacing were incorrect on mobile.

## Root cause

The toast content used a fixed desktop width at every breakpoint, and the mobile region used a smaller bottom offset.

## Fix

Make the fixed content width in `Toast.tsx` apply at the small breakpoint and above. Set each mobile toast list to 90 viewport-width units, tighten its padding, and raise the region in `ToastRegion.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
