---
pr: 99
title: "fix: unified list view set store function reactivity"
date: 2025-11-13
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListView.tsx"
severity: user-facing
source: enriched
---

# fix: unified list view set store function reactivity

[#99](https://github.com/macro-inc/macro/pull/99), merged 2025-11-13.

## Symptom

Entity-type, file-type, and sender filter updates in the unified list were passed to the
store in the wrong shape.

## Root cause

`UnifiedListView` collected the setter arguments into a rest array, then passed that
array as a single value at each selected view's filter path.

## Fix

`js/app/packages/app/component/UnifiedListView.tsx` now spreads the original arguments
after the filter path. This lets `setViewDataStore` apply its normal setter overloads to
the selected view's filters.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
