---
pr: 93
title: "fix: sorted entities reactivity"
date: 2025-11-12
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/UnifiedInfiniteList.tsx"
severity: user-facing
source: enriched
---

# fix: sorted entities reactivity

[#93](https://github.com/macro-inc/macro/pull/93), merged 2025-11-12.

## Symptom

The unified list could miss sorted entity changes when deciding whether to show the empty state or fetch another page.

## Root cause

`createUnifiedInfiniteList` in `UnifiedInfiniteList.tsx` subscribed to the backing store in effects that depend on the derived `sortedEntities` list.

## Fix

Subscribe the empty-state and viewport-fill effects to `sortedEntities`, using its length for the empty-state dependency. Compute the 90 percent pagination trigger from the same accessor under `untrack`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
