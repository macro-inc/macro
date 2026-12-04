---
pr: 3980
title: "fix(soup): group by FE performance and bugs"
date: 2026-06-10
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/create-grouped-soup-queries.ts"
  - "js/app/packages/app/component/next-soup/soup-view/create-infinite-queries.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/queries/soup/items.ts"
severity: user-facing
source: enriched
---

# fix(soup): group by FE performance and bugs

[#3980](https://github.com/macro-inc/macro/pull/3980), merged 2026-06-10.

## Symptom

Switching the list's grouping could display results from the previous grouping while the new one loaded.

## Root cause

`useSoupAstItemsQuery` always reused previous data as a placeholder, even when `groupBy` changed. Grouped queries also combined raw pages before mapping entities.

## Fix

Reuse placeholder data only when the grouping matches in `queries/soup/items.ts`. Map grouped pages separately and retain keyed query instances in `create-infinite-queries.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
