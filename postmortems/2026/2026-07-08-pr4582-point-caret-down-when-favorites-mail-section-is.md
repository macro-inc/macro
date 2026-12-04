---
pr: 4582
title: "fix(sidebar): point caret down when Favorites/Mail section is expanded"
date: 2026-07-08
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/favorites-section.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): point caret down when Favorites/Mail section is expanded

[#4582](https://github.com/macro-inc/macro/pull/4582), merged 2026-07-08.

## Symptom

The Favorites and Mail sidebar carets pointed up when their groups were expanded.

## Root cause

`FavoritesGroup` and `SidebarMailLink` used a down caret with a 180-degree rotation
applied in the expanded state.

## Fix

`js/app/packages/app/component/app-sidebar/favorites-section.tsx` and `sidebar.tsx` use
a right-pointing caret. A 90-degree rotation points it down while expanded.

## How it was found

A user reported that the Favorites disclosure caret pointed the wrong way.

## Prevention

No new regression test added.

## Prior art

None found.
