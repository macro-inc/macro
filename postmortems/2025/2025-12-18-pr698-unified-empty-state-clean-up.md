---
pr: 698
title: "fix: unified empty state clean up"
date: 2025-12-18
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListEmptyState.tsx"
  - "js/app/packages/app/component/UnifiedListView.tsx"
  - "js/app/packages/macro-entity/src/components/UnifiedInfiniteList.tsx"
severity: user-facing
source: enriched
---

# fix: unified empty state clean up

[#698](https://github.com/macro-inc/macro/pull/698), merged 2025-12-18.

## Symptom

The unified list could show the empty-state help drawer when it had items or was still updating.

## Root cause

The list tracked a delayed no-results flag separately from its loading and view state. `EmptyStateHelpDrawer` opened its drawer immediately when mounted.

## Fix

`UnifiedInfiniteList.tsx` renders the empty state using the current view, search text, and loading state. `UnifiedListEmptyState.tsx` waits two seconds before opening the help drawer and cleans up when the empty state unmounts.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#621](https://github.com/macro-inc/macro/pull/621): previously differentiated the search empty state in the unified list.
