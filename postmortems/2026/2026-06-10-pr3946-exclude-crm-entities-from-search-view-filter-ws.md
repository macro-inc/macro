---
pr: 3946
title: "fix(search): exclude crm entities from search view, filter ws-inserted entities client-side"
date: 2026-06-10
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/soup-filter-presets.ts"
  - "js/app/packages/app/component/command/CommandMenu.tsx"
  - "js/app/packages/app/component/command/category-search-filters.ts"
  - "js/app/packages/app/component/next-soup/filters/configs/entity.ts"
  - "js/app/packages/app/component/next-soup/filters/configs/index.ts"
  - "js/app/packages/app/component/next-soup/filters/predicates.ts"
  - "js/app/packages/app/component/next-soup/soup-view/create-search-state.ts"
severity: user-facing
source: enriched
---

# fix(search): exclude crm entities from search view, filter ws-inserted entities client-side

[#3946](https://github.com/macro-inc/macro/pull/3946), merged 2026-06-10.

## Symptom

CRM and foreign rows could appear in the search feed, including after live updates or an
uncategorized Command-K search.

## Root cause

The search preset conditionally included the CRM exclusion, WebSocket insertions
bypassed the server filters, and Command-K defaulted to empty filters.

## Fix

`js/app/packages/app/component/app-sidebar/soup-filter-presets.ts` applies the server
exclusions consistently. The Soup filter configuration adds the `search-supported`
predicate for cache insertions, and `CommandMenu.tsx` applies the preset when no
override is supplied.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
