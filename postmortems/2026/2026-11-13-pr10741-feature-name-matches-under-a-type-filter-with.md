---
pr: 10741
title: "fix(search): feature name matches under a type filter, with properties"
date: 2026-11-13
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/queries/featured-documents.test.ts"
  - "apps/web/src/features/next-soup/queries/featured-documents.ts"
  - "apps/web/src/features/next-soup/soup-view/create-search-state.test.ts"
  - "apps/web/src/features/next-soup/soup-view/create-search-state.ts"
  - "apps/web/src/features/next-soup/soup-view/featured-search-results.test.ts"
  - "apps/web/src/features/next-soup/soup-view/featured-search-results.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): feature name matches under a type filter, with properties

[#10741](https://github.com/macro-inc/macro/pull/10741), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

Two problems with Featured Results in the Search view, both reproduced on dev:

- With any Type filter applied, the Featured Results section disappeared and the list stayed empty until the search service answered. A type-narrowed query excludes every other type with placeholder ids, including a placeholder channel id, and the view read any channel id as "this search is scoped to a channel" and hid all name matches.
- A featured task showed no status, priority or assignee until the search service returned the same task, and never when it did not (a query the service does not run, or a match outside its first page). Name matches come from Quick Access, which carries no properties.

## Fix

Featured rows are still the local name matches. The documents and tasks among them (at most three) are now also read as Soup rows through the existing Soup items query with a literal id filter, cache first, so they render with the same row data as the results below them. The match keeps its own name highlight.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/queries/featured-documents.test.ts`
- `apps/web/src/features/next-soup/soup-view/create-search-state.test.ts`
- `apps/web/src/features/next-soup/soup-view/featured-search-results.test.ts`
- `apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx`

## Prior art

_not recorded_
