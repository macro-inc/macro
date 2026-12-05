---
pr: 13090
title: "fix(search): say why phone Search found nothing, as the Search view does"
date: 2026-12-02
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchStarters.tsx"
  - "apps/web/src/features/next-soup/soup-view/search-empty-reading.ts"
  - "apps/web/src/features/next-soup/soup-view/search-empty-state.tsx"
severity: user-facing
source: enriched
---

# fix(search): say why phone Search found nothing, as the Search view does

[#13090](https://github.com/macro-inc/macro/pull/13090), merged 2026-12-02.

## Symptom

Phone Search showed a generic No results message for unsupported Trash and Spam searches or unknown operator names.

## Root cause

The desktop empty-state interpretation and actions were local to the Search view, so mobile did not use them.

## Fix

Extract `createSearchEmptyReading` and use it from the phone results view. Offer the closest recognized name or the matching Mail folder action when applicable.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/command/mobile/MobileSearchResults.test.tsx` covers the specific empty-state explanations and actions.

## Prior art

- [#13069](https://github.com/macro-inc/macro/pull/13069): It added the desktop explanations reused here.
