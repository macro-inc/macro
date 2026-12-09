---
pr: 1876
title: "fix(layout): hide sidebar when not authenticated"
date: 2026-03-10
area: "layout"
crates: []
paths:
  - "js/app/packages/app/component/Layout.tsx"
severity: user-facing
source: enriched
---

# fix(layout): hide sidebar when not authenticated

[#1876](https://github.com/macro-inc/macro/pull/1876), merged 2026-03-10.

## Symptom

The app sidebar was visible when the viewer was unauthenticated.

## Root cause

`Layout.tsx` rendered `AppSidebar` without checking authentication state.

## Fix

`Layout` wraps `AppSidebar` in `Show` with `isAuthenticated()` as its condition. Signed-out viewers no longer render the sidebar.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
