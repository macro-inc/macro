---
pr: 2740
title: "fix(search): render name highlight when not on first result"
date: 2026-04-21
area: "search"
crates: []
paths:
  - "js/app/packages/queries/soup/transform-utils.ts"
severity: user-facing
source: backfilled
---

# fix(search): render name highlight when not on first result

[#2740](https://github.com/macro-inc/macro/pull/2740), merged 2026-04-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- `getSearchData` in `transform-utils.ts` read `highlight.name` only from `data.results[0]`
- When a document had both a content match (node_id present, no name highlight) and a name match (node_id null, name highlight set), the name match was always second, so its `highlight.name` was dropped and the sidebar showed no highlighted snippet
- Switched to `find(r => r.highlight.name)` so the name highlight is picked up from whichever result actually carries it

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
