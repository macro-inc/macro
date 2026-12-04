---
pr: 13311
title: "fix(search): keep suggesting people whose inbox is shared with you after from:me"
date: 2026-12-03
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchStarters.test.tsx"
  - "apps/web/src/features/next-soup/core/search-operator-completions.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/core/search-unmatched.test.ts"
  - "apps/web/src/features/next-soup/soup-view/empty-states.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-values.test.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-values.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-keys.test.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): keep suggesting people whose inbox is shared with you after from:me

[#13311](https://github.com/macro-inc/macro/pull/13311), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Search's suggestions treated every inbox the person can open, shared ones included, as covered by `from:me`, so after `from:me` they left out people whose inbox someone shared with the person, while the search service reads `from:me` as only the inboxes the person owns. The suggestions now read it the same way; `inbox:` still offers every inbox, and the agent guide says so.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/mobile/MobileSearchResults.test.tsx`
- `apps/web/src/features/command/mobile/MobileSearchStarters.test.tsx`
- `apps/web/src/features/next-soup/core/search-operator-completions.test.ts`
- `apps/web/src/features/next-soup/core/search-unmatched.test.ts`
- `apps/web/src/features/next-soup/soup-view/empty-states.test.tsx`
- `apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-values.test.ts`
- `apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-keys.test.tsx`

## Prior art

_not recorded_
