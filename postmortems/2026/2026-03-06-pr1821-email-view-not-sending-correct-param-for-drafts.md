---
pr: 1821
title: "fix(soup): email view not sending correct param for drafts and sent"
date: 2026-03-06
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/soup-filter-presets.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: enriched
---

# fix(soup): email view not sending correct param for drafts and sent

[#1821](https://github.com/macro-inc/macro/pull/1821), merged 2026-03-06.

## Symptom

Soup's Drafts and Sent tabs could send an incorrect email view to the backend.

## Root cause

The preset and view context split email view selection from the rest of the `SoupItemsQueryFilters` request data.

## Fix

Put explicit `emailView` values into the relevant presets in `soup-filter-presets.ts`. Carry `SoupBody` through `soup-view-context.tsx` so the request includes the selected email view.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1513](https://github.com/macro-inc/macro/pull/1513): Earlier fix to Soup's email view parameter.
