---
pr: 2261
title: "fix[soup]: show filter chip for email"
date: 2026-03-30
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/use-filter-refinements.ts"
severity: user-facing
source: enriched
---

# fix[soup]: show filter chip for email

[#2261](https://github.com/macro-inc/macro/pull/2261), merged 2026-03-30.

## Symptom

The email filter did not appear as a chip in the unified list.

## Root cause

`use-filter-refinements.ts` included `email` in `TAB_ONLY_FILTERS`.

## Fix

Remove `email` from the tab-only filter set. The refinement builder can now include it as a chip.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
