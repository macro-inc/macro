---
pr: 13063
title: "fix(search): keep phone Search from crashing while a filter is typed"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
severity: user-facing
source: backfilled
---

# fix(search): keep phone Search from crashing while a filter is typed

[#13063](https://github.com/macro-inc/macro/pull/13063), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Phone Search could fall to "Something went terribly wrong" while a filter was typed, with "Stale read from <Match>" thrown from `setQuery`. The name results sit in a non-keyed `<Match>` whose value reads the match's condition, so their own computations track it; once the typed text became an operator that ends the name results, any of them that ran in that update before the `Switch` disposed them read an ended match and threw, and which ran first depended on subscription order, so it happened only sometimes.

The name results now read their search from the same `names()` memo the match tests, kept at its last value once it ends, so a late read gets the last search instead of throwing. The test reads the name results' query in the update that ends them, which throws without the change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/mobile/MobileSearchResults.test.tsx`

## Prior art

_not recorded_
