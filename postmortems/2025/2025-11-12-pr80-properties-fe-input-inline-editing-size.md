---
pr: 80
title: "fix [properties-fe] - input inline editing size"
date: 2025-11-12
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/component/Properties/components/property-display/TextValue.tsx"
severity: user-facing
source: enriched
---

# fix [properties-fe] - input inline editing size

[#80](https://github.com/macro-inc/macro/pull/80), merged 2025-11-12.

## Symptom

Empty text properties used a different inline editor layout from populated text properties.

## Root cause

`TextValue` in `js/app/packages/core/component/Properties/components/property-display/TextValue.tsx` returned a separate editing branch for empty values, with its own full-width input.

## Fix

`TextValue` uses the same editor for empty and populated values. It renders the empty placeholder inside the shared display button.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
