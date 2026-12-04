---
pr: 3389
title: "fix(soup): not all groups displayed"
date: 2026-05-19
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: enriched
---

# fix(soup): not all groups displayed

[#3389](https://github.com/macro-inc/macro/pull/3389), merged 2026-05-19.

## Symptom

Some groups were missing from grouped Soup views.

## Root cause

`SoupViewContextProvider` used the same 100-item query limit for grouped and ungrouped requests, which could cut off entire groups.

## Fix

`soup-view-context.tsx` increases the fetch limit to 2,000 when grouping is active. Ungrouped requests retain the 100-item limit.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
