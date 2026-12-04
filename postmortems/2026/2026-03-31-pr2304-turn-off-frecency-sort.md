---
pr: 2304
title: "fix: turn off frecency sort"
date: 2026-03-31
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/sort-options.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: enriched
---

# fix: turn off frecency sort

[#2304](https://github.com/macro-inc/macro/pull/2304), merged 2026-03-31.

## Symptom

Soup offered Frecency in its sort menu.

## Root cause

`sort-options.tsx` registered Frecency in the menu and client sort config, and `soup-view-context.tsx` accepted it as an API sort method.

## Fix

The change removes the option, its client comparator, and its API sort method registration.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
