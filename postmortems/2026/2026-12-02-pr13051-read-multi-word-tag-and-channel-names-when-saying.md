---
pr: 13051
title: "fix(search): read multi-word tag and channel names when saying why a search waits"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/queries/mobile-full-text-search.test.ts"
  - "apps/web/src/features/command/queries/mobile-full-text-search.ts"
  - "apps/web/src/features/next-soup/core/search-unmatched.test.ts"
  - "apps/web/src/features/next-soup/core/search-unmatched.ts"
  - "apps/web/src/features/next-soup/soup-view/search-empty-state.tsx"
severity: user-facing
source: backfilled
---

# fix(search): read multi-word tag and channel names when saying why a search waits

[#13051](https://github.com/macro-inc/macro/pull/13051), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

With a tag you have named "team offsite", `tag:team offsite -birds` waits for a word as a search of only minus-words should, but Search said "Finish the filter, or add a word to search for." `searchWaitReason` parsed the text again without the names the lookup knows, so "offsite" read as a word of its own. It now takes the lookup and reads known multi-word tag and channel names whole, as the search and the filters do, for the Search view's empty state and phone Search alike.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/queries/mobile-full-text-search.test.ts`
- `apps/web/src/features/next-soup/core/search-unmatched.test.ts`

## Prior art

_not recorded_
