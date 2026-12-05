---
pr: 13057
title: "fix(search): say Searching on phone while an empty list reads on"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/command/mobile/create-search-scroll-restoration.test.ts"
  - "apps/web/src/features/command/mobile/create-search-scroll-restoration.ts"
  - "apps/web/src/features/command/queries/mobile-full-text-search.test.ts"
  - "apps/web/src/features/command/queries/mobile-full-text-search.ts"
severity: user-facing
source: enriched
---

# fix(search): say Searching on phone while an empty list reads on

[#13057](https://github.com/macro-inc/macro/pull/13057), merged 2026-12-02.

## Symptom

Phone Search could report No results while it was still reading empty pages, then show results seconds later.

## Root cause

`MobileFullTextResults` stopped showing pending state after the first page. Impossible filters or empty restored lists could also leave pagination in the wrong state.

## Fix

`MobileSearchResults.tsx` keeps Searching visible while an empty list has more pages and no error. `mobile-full-text-search.ts` skips impossible queries, and `create-search-scroll-restoration.ts` enables pagination after an empty restore.

## How it was found

The PR body records a search that displayed No results for about seven seconds before returning matches.

## Prevention

`MobileSearchResults.test.tsx`, `mobile-full-text-search.test.ts`, and `create-search-scroll-restoration.test.ts` cover read-on, matching nothing, and empty restoration.

## Prior art

None found.
