---
pr: 4348
title: "fix(search): cancel in-flight requests when query changes"
date: 2026-06-25
area: "search"
crates: []
paths:
  - "js/app/packages/queries/soup/search.ts"
severity: user-facing
source: backfilled
---

# fix(search): cancel in-flight requests when query changes

[#4348](https://github.com/macro-inc/macro/pull/4348), merged 2026-06-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Wire TanStack's `ctx.signal` into `searchClient.search` and `searchClient.searchChannel` so a pending search request is aborted when the query term changes. This restores the request cancellation that was dropped when search moved to `useSearchSoupQuery` in the soup rewrite (#1248).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
