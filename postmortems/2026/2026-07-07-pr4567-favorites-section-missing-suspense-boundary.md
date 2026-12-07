---
pr: 4567
title: "fix(sidebar): favorites section missing suspense boundary"
date: 2026-07-07
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): favorites section missing suspense boundary

[#4567](https://github.com/macro-inc/macro/pull/4567), merged 2026-07-07.

## Symptom

_not recorded_

## Root cause

`AppSidebar` rendered `FavoritesSection` without a local Suspense boundary.

## Fix

Wrap `FavoritesSection` in `Suspense` in `sidebar.tsx`. Loading favorites can suspend within the sidebar section boundary.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
