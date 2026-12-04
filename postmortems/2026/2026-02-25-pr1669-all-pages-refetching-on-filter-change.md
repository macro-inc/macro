---
pr: 1669
title: "fix(soup): all pages refetching on filter change"
date: 2026-02-25
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): all pages refetching on filter change

[#1669](https://github.com/macro-inc/macro/pull/1669), merged 2026-02-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Adds clearing the query cache of all pages except the first one when setting the query filters so that when coming back to the active query, it doesn't refetching all the pages that were fetched before
- Removes fetching more based on the index of the rendered element. This was added to allow fetching more for views that were driven solely by client side filters and so could have less data than the backend. But this is no longer the case because the inbox and other views are now fetched using query filters

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
