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
source: enriched
---

# fix(soup): all pages refetching on filter change

[#1669](https://github.com/macro-inc/macro/pull/1669), merged 2026-02-25.

## Symptom

Returning to a previously used soup filter refetched every page loaded during the earlier visit.

## Root cause

`SoupViewContextProvider` left all cached infinite-query pages in place when changing filters. `soup-view.tsx` also still fetched more based on the rendered item index.

## Fix

In `soup-view-context.tsx`, keep only the first page of the outgoing query before changing filters, so returning to it only refetches that page. Remove item-index-triggered pagination in `soup-view.tsx` because the views now use server-side query filters.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
