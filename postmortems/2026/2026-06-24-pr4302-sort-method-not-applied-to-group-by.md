---
pr: 4302
title: "fix(soup): sort method not applied to group by"
date: 2026-06-24
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/create-grouped-soup-queries.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/queries/soup/items.ts"
  - "js/app/packages/service-clients/service-storage/client.ts"
severity: user-facing
source: enriched
---

# fix(soup): sort method not applied to group by

[#4302](https://github.com/macro-inc/macro/pull/4302), merged 2026-06-24.

## Symptom

Grouped Soup results ignored the selected sort method.

## Root cause

The group fetch in `createGroupedSoupQueries` did not forward `sort_method` from the view parameters.

## Fix

Include the selected sort in the request in `create-grouped-soup-queries.ts`. Narrow the grouped sort type to exclude frecency.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4025](https://github.com/macro-inc/macro/pull/4025): worked on the same grouped Soup query path.
