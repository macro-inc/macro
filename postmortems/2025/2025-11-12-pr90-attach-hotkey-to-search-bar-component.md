---
pr: 90
title: "fix: attach hotkey to search bar component"
date: 2025-11-12
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/Soup.tsx"
  - "js/app/packages/app/component/UnifiedListView.tsx"
  - "js/app/packages/core/constant/featureFlags.ts"
  - "js/app/packages/core/types/view.ts"
severity: user-facing
source: enriched
---

# fix: attach hotkey to search bar component

[#90](https://github.com/macro-inc/macro/pull/90), merged 2025-11-12.

## Symptom

Pressing `/` did not focus the search input in projects.

## Root cause

`Soup.tsx` owned the `/` registration even though `UnifiedListView.tsx` rendered the shared `SearchBar`.

## Fix

`SearchBar` in `UnifiedListView.tsx` now registers `/` in its split's hotkey scope and disposes the registration when it unmounts. The patch also removes the `ENABLE_SEARCH_VIEW` flag and enables the `all` view directly in `view.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
