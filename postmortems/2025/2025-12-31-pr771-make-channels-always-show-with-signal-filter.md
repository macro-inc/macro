---
pr: 771
title: "fix(unified-list): Make channels always show with signal filter"
date: 2025-12-31
area: "unified-list"
crates: []
paths:
  - "js/app/packages/app/component/soupFilters.ts"
severity: user-facing
source: enriched
---

# fix(unified-list): Make channels always show with signal filter

[#771](https://github.com/macro-inc/macro/pull/771), merged 2025-12-31.

## Symptom

Channels absent from recent views were missing with the Signal filter selected.

## Root cause

The channel branch of `signalFilter` in `js/app/packages/app/component/soupFilters.ts` required `hasRecentlyViewed(entity)`.

## Fix

Return true for channels in that branch. Channel inclusion under Signal no longer depends on recent views.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#639](https://github.com/macro-inc/macro/pull/639): adjusted channel inclusion in the companion Noise filter.
