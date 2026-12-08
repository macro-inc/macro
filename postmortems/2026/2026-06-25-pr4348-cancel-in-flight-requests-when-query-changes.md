---
pr: 4348
title: "fix(search): cancel in-flight requests when query changes"
date: 2026-06-25
area: "search"
crates: []
paths:
  - "js/app/packages/queries/soup/search.ts"
severity: user-facing
source: enriched
---

# fix(search): cancel in-flight requests when query changes

[#4348](https://github.com/macro-inc/macro/pull/4348), merged 2026-06-25.

## Symptom

A pending Soup or channel search request could keep running after the query term changed.

## Root cause

The search query functions in `js/app/packages/queries/soup/search.ts` did not forward TanStack Query's abort signal to the search client.

## Fix

Pass `ctx.signal` to both `searchClient.search` and `searchClient.searchChannel`. Replacing a query can now abort its pending request.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1248](https://github.com/macro-inc/macro/pull/1248): moved search to the query flow where cancellation was dropped.
