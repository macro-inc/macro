---
pr: 3029
title: "fix(search): navigating should not refocus search bar"
date: 2026-05-04
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-filters-bar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/search-controllers.ts"
severity: user-facing
source: backfilled
---

# fix(search): navigating should not refocus search bar

[#3029](https://github.com/macro-inc/macro/pull/3029), merged 2026-05-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

switches to a request focus pattern instead of autofocus where only clicking into search or using / hotkey sets focus

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
