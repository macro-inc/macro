---
pr: 12161
title: "fix(search): open phone Search on what its opener picked"
date: 2026-11-25
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/core/universal-input-mode.test.ts"
  - "apps/web/src/features/command/core/universal-input-mode.ts"
  - "apps/web/src/features/command/mobile/MobileSearchInput.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchStarters.tsx"
  - "apps/web/src/features/command/mobile/create-mobile-search-entry.ts"
  - "apps/web/src/features/command/mobile/mobileSearchState.test.ts"
  - "apps/web/src/features/command/mobile/mobileSearchState.ts"
  - "apps/web/src/features/command/mobile/search-starters.test.ts"
  - "apps/web/src/features/command/mobile/search-starters.ts"
  - "apps/web/src/features/command/queries/mobile-full-text-search.test.ts"
  - "apps/web/src/features/command/queries/mobile-full-text-search.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): open phone Search on what its opener picked

[#12161](https://github.com/macro-inc/macro/pull/12161), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

On a phone, opening Search from something that picks what to search ignored the pick. That covers a tag mention, a tag's **Filter by**, the tags card, and the universal input's search. Search opened on whatever the dock session held, or empty, while desktop opens it on the tag or the draft's query.

Touch Search started its session from its own `mobileSearch.session` snapshot or from the open dock session. It never read the opener's `search.text` / `search.bindings` entry state or the `initialQuery` / `initialBindings` route params that desktop Search reads.

## Fix

```
opener ──► Search entry ──► snapshot? ── yes ──► restore it
                                │
                                no
                                ▼
                        opener text? ── yes ──► session(text, bindings, as a search)
                                │
                                no ──► open dock session, or empty
```

The phone session now carries the opener's bindings, as desktop's `search.bindings` does, and reads them with the same `searchQueryParts`:
- bound tokens leave the service's text and go with the request as filters by id;
- a bound token alone lists through the feed by id;
- editing a bound token lets go of it (`searchBindingsIn`).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/core/universal-input-mode.test.ts`
- `apps/web/src/features/command/mobile/MobileSearchResults.test.tsx`
- `apps/web/src/features/command/mobile/mobileSearchState.test.ts`
- `apps/web/src/features/command/mobile/search-starters.test.ts`
- `apps/web/src/features/command/queries/mobile-full-text-search.test.ts`

## Prior art

_not recorded_
