---
pr: 13045
title: "fix(search): wait for a word on phone for minus-words alone"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/command/queries/mobile-full-text-search.test.ts"
  - "apps/web/src/features/command/queries/mobile-full-text-search.ts"
  - "apps/web/src/features/next-soup/soup-view/search-empty-state.tsx"
  - "apps/web/src/features/next-soup/soup-view/search-wait-message.ts"
severity: user-facing
source: backfilled
---

# fix(search): wait for a word on phone for minus-words alone

[#13045](https://github.com/macro-inc/macro/pull/13045), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Phone Search sent a search made only of minus-words, such as `-birds`, to the search service. The service refuses it for want of a word. The phone showed "Search failed" with a Retry that failed the same way; since the refusal stopped counting as a failure it showed "No results" instead. Desktop Search holds that search back and says "Words after a minus are left out. Add a word to search for."

## Fix

By the Search view's precedent:

- **Typed operators on:** `createMobileFullTextSearch` sends nothing while `searchQueryParts(...).waitsForWord` is set, as desktop's `serviceText` does. Operators alone still list through the feed only when their text has no minus-word, so `type:task -birds` waits as on desktop instead of listing every task.
- **Typed operators off:** `createMobileCategoryFullTextSearch` sends the text as typed, as desktop does with the flag off. The service's refusal for want of a word (`OPERATORS_NEED_A_WORD`) now reads as waiting there too, not as a failure.
- Both expose `waits()`, the reason from desktop's `searchWaitReason`. `MobileFullTextResults` shows that reason's line in place of "No results".
- `searchWaitMessage` (new, `soup-view/search-wait-message.ts`) maps a reason to its line for the desktop empty state and the phone list.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/mobile/MobileSearchResults.test.tsx`
- `apps/web/src/features/command/queries/mobile-full-text-search.test.ts`

## Prior art

_not recorded_
