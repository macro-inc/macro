---
pr: 13090
title: "fix(search): say why phone Search found nothing, as the Search view does"
date: 2026-12-02
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchStarters.tsx"
  - "apps/web/src/features/next-soup/soup-view/search-empty-reading.ts"
  - "apps/web/src/features/next-soup/soup-view/search-empty-state.tsx"
severity: user-facing
source: backfilled
---

# fix(search): say why phone Search found nothing, as the Search view does

[#13090](https://github.com/macro-inc/macro/pull/13090), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Phone Search's own list said only "No results" for `in:trash` and `in:spam`, which the search never holds, and for an `in:`, `tag:` or `inbox:` name that names nothing. The Search view says **Search doesn't reach Trash** with **Open Trash**, and **No channel or label named "…".** with **Did you mean …?** offering the closest name.

## Fix

- The Search view's reading of an empty search moves out of `SearchEmptyState` into `createSearchEmptyReading` (`soup-view/search-empty-reading.ts`), unchanged. It covers the person names it asks the directory about, the mail labels `in:` reaches, the operator that names nothing with its closest fix (`unmatchedSearchOperator`, `searchOperatorFix`), and the folder the search never holds. `unmatchedSearchMessage` gives the line, and `useOpenMailFolder` opens Mail on the folder.
- The Search view's empty state reads it as before.
- Phone Search's full-text list reads it with typed search on, in place of its plain line:
  - for a folder: the folder line and **Open Trash** / **Open Spam**;
  - otherwise the name line, with **Did you mean …?**, which writes the fix into the field and puts the caret back there. `focusSearchAtEnd` is now exported from the starters for this.
  - The wait line and No results stay for the rest.
- Docs: the search page says these lines show on a computer or a phone.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/mobile/MobileSearchResults.test.tsx`

## Prior art

_not recorded_
