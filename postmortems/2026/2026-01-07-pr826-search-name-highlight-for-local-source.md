---
pr: 826
title: "fix: search name highlight for local source"
date: 2026-01-07
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/UnifiedInfiniteList.tsx"
severity: user-facing
source: enriched
---

# fix: search name highlight for local source

[#826](https://github.com/macro-inc/macro/pull/826), merged 2026-01-07.

## Symptom

Unified search results could lose their local fuzzy name highlights when merged with service results.

## Root cause

`mergeSearchEntities` in `UnifiedInfiniteList.tsx` always preferred a truthy service `nameHighlight`, even when only the local value contained highlight markup.

## Fix

When both sources provide a `nameHighlight`, prefer the longer string, which can include the markup. Use the available value when only one source provides one.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
