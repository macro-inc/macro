---
pr: 985
title: "fix(property): date display"
date: 2026-01-14
area: "property"
crates: []
paths:
  - "js/app/packages/core/component/Properties/utils/formatting.ts"
severity: user-facing
source: enriched
---

# fix(property): date display

[#985](https://github.com/macro-inc/macro/pull/985), merged 2026-01-14.

## Symptom

A date property could display a different calendar day from the underlying timestamp's local date.

## Root cause

`formatDate` in `Properties/utils/formatting.ts` extracted the UTC date with `toISOString()` and reinterpreted it as local midnight.

## Fix

Format the original `Date` directly with `toLocaleDateString`. This uses the timestamp's local calendar day without a UTC-date round trip.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
