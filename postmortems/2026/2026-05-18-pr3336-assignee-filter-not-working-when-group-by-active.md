---
pr: 3336
title: "fix(soup): assignee filter not working when group by active"
date: 2026-05-18
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: enriched
---

# fix(soup): assignee filter not working when group by active

[#3336](https://github.com/macro-inc/macro/pull/3336), merged 2026-05-18.

## Symptom

The assignee filter did not update grouped results in the unified list.

## Root cause

The per-group query key in `soup-view-context.tsx` lacked the parent items query's data version, so a refreshed group could reuse the old cached pages.

## Fix

`SoupViewContextProvider` appends `itemsQuery.dataUpdatedAt` to each grouped query key. The per-group cache is keyed to the latest parent query data.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
