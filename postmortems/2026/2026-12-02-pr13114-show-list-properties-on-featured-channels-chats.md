---
pr: 13114
title: "fix(search): show list properties on featured channels, chats and folders"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/queries/featured-documents.test.ts"
  - "apps/web/src/features/next-soup/queries/featured-documents.ts"
  - "apps/web/src/features/next-soup/queries/featured-rows.test.ts"
  - "apps/web/src/features/next-soup/queries/featured-rows.ts"
  - "apps/web/src/features/next-soup/soup-view/featured-search-results.test.ts"
  - "apps/web/src/features/next-soup/soup-view/featured-search-results.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): show list properties on featured channels, chats and folders

[#13114](https://github.com/macro-inc/macro/pull/13114), merged 2026-12-02.

## Symptom

Featured Search channels lacked their latest message and sender, and featured chats and
folders could lack their properties.

## Root cause

Quick Access name matches held only basic metadata. The featured row hydration read
documents by ID but omitted other entity types.

## Fix

`apps/web/src/features/next-soup/queries/featured-rows.ts` performs a cache-first Soup
lookup by typed IDs. `soup-view/featured-search-results.ts` and the view context pass
visible matches, including more chat rows when expanded.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/queries/featured-rows.test.ts`,
`soup-view/featured-search-results.test.ts`, and `soup-view-context.mount.test.tsx`
cover hydration and visible search matches.

## Prior art

- [#10741](https://github.com/macro-inc/macro/pull/10741): Hydrates featured name matches with properties under a type filter.
- [#12087](https://github.com/macro-inc/macro/pull/12087): Introduces featured name matches.
