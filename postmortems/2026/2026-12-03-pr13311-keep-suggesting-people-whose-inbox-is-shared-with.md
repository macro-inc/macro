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
source: enriched
---

# fix(search): keep suggesting people whose inbox is shared with you after from:me

[#13311](https://github.com/macro-inc/macro/pull/13311), merged 2026-12-03.

## Symptom

After typing `from:me`, Search suggestions could omit people who had shared an inbox with the viewer.

## Root cause

The completions logic used all accessible inbox addresses to deduplicate `from:me`, while the search service treats that operator as owned inboxes only.

## Fix

`search-operator-values.ts` supplies an owned-inbox list separately. `search-operator-completions.ts` uses it for `from:me` and keeps all accessible inboxes available for `inbox:`.

## How it was found

_not recorded_

## Prevention

`search-operator-completions.test.ts` and `search-operator-values.test.ts` cover owned and shared inbox suggestion behavior.

## Prior art

None found.
