---
pr: 647
title: "fix: search invalid date"
date: 2025-12-15
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/queries/search.ts"
severity: user-facing
source: enriched
---

# fix: search invalid date

[#647](https://github.com/macro-inc/macro/pull/647), merged 2025-12-15.

## Symptom

An email search result with no usable message timestamps could show an invalid date.

## Root cause

In `useMapSearchResponseItem` in `queries/search.ts`, `Math.max` returned negative infinity for an empty list of timestamps. The nullish fallback accepted that value.

## Fix

The mapper filters out missing timestamps before checking their count. It uses `null` for an empty list so the fallback can run and computes the maximum only for a nonempty list.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
