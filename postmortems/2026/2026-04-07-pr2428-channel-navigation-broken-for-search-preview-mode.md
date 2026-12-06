---
pr: 2428
title: "fix: channel navigation broken for search preview mode"
date: 2026-04-07
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/create-search-state.ts"
  - "js/app/packages/core/util/compareUtils.ts"
severity: user-facing
source: enriched
---

# fix: channel navigation broken for search preview mode

[#2428](https://github.com/macro-inc/macro/pull/2428), merged 2026-04-07.

## Symptom

Keyboard navigation in Soup search preview could jump back to the first result.

## Root cause

Preview fetches updated the entity pool, and `featuredIds` in `create-search-state.ts` returned a fresh array even when the result IDs were unchanged. The focus effect reran on that reference change.

## Fix

The memo compares the ID arrays by value with `arrayEquals`. It retains the existing result when the ordered IDs match, so preview data loading does not retrigger the focus reset.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
