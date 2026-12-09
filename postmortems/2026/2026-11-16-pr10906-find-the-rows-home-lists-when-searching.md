---
pr: 10906
title: "fix(home): find the rows Home lists when searching"
date: 2026-11-16
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/home/queries/home-listed-search.test.ts"
  - "apps/web/src/features/home/queries/home-listed-search.ts"
  - "apps/web/src/features/home/queries/use-home-query.test.ts"
  - "apps/web/src/features/home/queries/use-home-query.ts"
  - "apps/web/src/features/home/work-feed/home-work-feed.ts"
  - "docs/agent-guide/home.md"
severity: user-facing
source: enriched
---

# fix(home): find the rows Home lists when searching

[#10906](https://github.com/macro-inc/macro/pull/10906), merged 2026-11-16.

## Symptom

Searching Home could omit a row that was visibly listed, including older email and some entity types.

## Root cause

Home used search-service hits even though the search index could not express feed membership, and the visible feed was not filtered locally by title.

## Fix

Keep the feed active during search and merge matching loaded titles ahead of other hits in `home-listed-search.ts`. Retain Home's read and type filters and hide the tutorial row while searching.

## How it was found

_not recorded_

## Prevention

Add ordering, deduplication, and query cases in `home-listed-search.test.ts` and `use-home-query.test.ts`.

## Prior art

None found.
