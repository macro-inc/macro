---
pr: 621
title: "fix: search has different empty state"
date: 2025-12-15
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/HelpDrawer.tsx"
  - "js/app/packages/app/component/Soup.tsx"
  - "js/app/packages/app/component/SoupContext.tsx"
  - "js/app/packages/app/component/UnifiedListEmptyState.tsx"
  - "js/app/packages/app/component/UnifiedListView.tsx"
severity: user-facing
source: enriched
---

# fix: search has different empty state

[#621](https://github.com/macro-inc/macro/pull/621), merged 2025-12-15.

## Symptom

An empty search in the unified list showed the default view's empty state.

## Root cause

`UnifiedListView.tsx` passed only the current view ID to `EmptyState`, leaving it unable to distinguish search results from the view's ordinary contents.

## Fix

`UnifiedListView` passes a search flag when the query contains text. `UnifiedListEmptyState.tsx` uses that flag to display “No results.” before view-specific cases can open the help drawer.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
