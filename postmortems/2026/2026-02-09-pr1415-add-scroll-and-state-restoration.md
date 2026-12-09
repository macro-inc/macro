---
pr: 1415
title: "fix(soup): add scroll and state restoration"
date: 2026-02-09
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/create-sort-state.ts"
  - "js/app/packages/app/component/next-soup/soup-view/sort-options.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): add scroll and state restoration

[#1415](https://github.com/macro-inc/macro/pull/1415), merged 2026-02-09.

## Symptom

Returning to Soup after opening an entity could reset list focus, filters, and scroll
position.

## Root cause

`SoupViewList` did not include focused entity, active filter IDs, or sort options in its
view cache, and initial focus handling selected the first row.

## Fix

`js/app/packages/app/component/next-soup/soup-view/soup-view.tsx` records focus,
filters, sort, and scroll state in `stateCache` per cache key. It restores saved state
when available and runs first-row initialization on a cache miss.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
