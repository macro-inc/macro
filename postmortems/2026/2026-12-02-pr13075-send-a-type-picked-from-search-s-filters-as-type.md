---
pr: 13075
title: "fix(search): send a type picked from Search's filters as type: does"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/core/search-operators.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: backfilled
---

# fix(search): send a type picked from Search's filters as type: does

[#13075](https://github.com/macro-inc/macro/pull/13075), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

With typed operators off, which is the Search view's filter row, picking Docs listed a handful of rows out of a full page of results. The Docs type's query (`SEARCH_INDEX_SEEDS['document-or-file']`) leaves tasks out with `exclude: { subType: ['task'] }`, but `buildSoupSearchRequest` maps only `include`, so the search service returned every document, tasks included, and the list's Docs predicate dropped them. Replaying the request the filter row builds against dev for one account: `pr` returned 96 results, 93 of them tasks, so the list showed 3 rows; `the` returned 97 with 73 tasks.

Typed `type:doc` doesn't have the problem: the service reads the operator and narrows the kinds itself (`narrow_kinds`), excluding tasks from the other documents.

## Fix

- Every type picked from Search's filter row goes to the service as the `type:` token typed search sends for it (`searchTypeToken`, from the operators' kind-to-type map), prepended to the words in the service text whenever words are typed. Two picked types send two tokens, which the service reads as alternatives, as it does typed. The Docs request then returns only documents: `type:doc pr` returned 20, all listed.
- Searches with no words are unchanged: they list through the feed with the filters, which already apply the exclusion.
- The filters stay on the request as before; the other kinds stay shut out by them, and the service narrows by the token on top.
- Tests: the filter row's Docs pick, and Docs with Tasks, send the same service text as typed `type:doc` and `type:doc type:task` for the same words (fails on main: the text was `pr`); every Search type's token reads back as that type, and two read as alternatives.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/core/search-operators.test.ts`
- `apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx`

## Prior art

_not recorded_
