---
pr: 1523
title: "fix: search merge empty local results"
date: 2026-02-17
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: enriched
---

# fix: search merge empty local results

[#1523](https://github.com/macro-inc/macro/pull/1523), merged 2026-02-17.

## Symptom

Search continued to show stale results when a local fuzzy search returned no matches.

## Root cause

`SoupViewContextProvider` returned the previous search state whenever the merged result was empty.

## Fix

`soup-view-context.tsx` removes that early return. An empty merge can replace the previous results.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
