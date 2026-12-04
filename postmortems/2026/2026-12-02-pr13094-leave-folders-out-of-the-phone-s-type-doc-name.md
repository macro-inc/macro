---
pr: 13094
title: "fix(search): leave folders out of the phone's type:doc name results"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/category-search-filters.ts"
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): leave folders out of the phone's type:doc name results

[#13094](https://github.com/macro-inc/macro/pull/13094), merged 2026-12-02.

## Symptom

Phone name search for `type:doc` could include folders and other non-document rows.

## Root cause

The mobile search mapped the operator to its broader Documents category.

## Fix

`category-search-filters.ts` lists the result buckets to exclude for the document type. `MobileSearchResults.tsx` filters those rows and retains a loading message until the eligible results arrive.

## How it was found

_not recorded_

## Prevention

`MobileSearchResults.test.tsx` covers the filtered results and pending-cache state.

## Prior art

None found.
