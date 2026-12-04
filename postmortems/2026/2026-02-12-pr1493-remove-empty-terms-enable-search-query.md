---
pr: 1493
title: "fix: remove empty terms enable search query"
date: 2026-02-12
area: "repo"
crates: []
paths:
  - "js/app/packages/queries/soup/search.ts"
severity: user-facing
source: enriched
---

# fix: remove empty terms enable search query

[#1493](https://github.com/macro-inc/macro/pull/1493), merged 2026-02-12.

## Symptom

The Soup search query could run with no search terms.

## Root cause

`useSearchSoupQuery` returned `true` from its enabled check when the term list was empty, bypassing the search flag and validation.

## Fix

`js/app/packages/queries/soup/search.ts` removes the empty-term shortcut. The search-service flag and `validSearchTerms()` now decide whether the query runs after the explicit enabled check.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
