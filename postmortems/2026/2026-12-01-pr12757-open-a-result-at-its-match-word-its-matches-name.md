---
pr: 12757
title: "fix(search): open a result at its match; word its matches; name the root"
date: 2026-12-01
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/entity/components/CollapsibleList.tsx"
  - "apps/web/src/features/entity/composed/list-entity/wide-layout.tsx"
  - "apps/web/src/features/entity/context/root-location.ts"
  - "apps/web/src/features/entity/extractors-search/content-hits.test.tsx"
  - "apps/web/src/features/entity/extractors-search/content-hits.tsx"
  - "apps/web/src/features/entity/index.ts"
  - "apps/web/src/features/next-soup/core/repeated-name-roots.test.ts"
  - "apps/web/src/features/next-soup/core/repeated-name-roots.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/lib/i18n/locales/en/search-results.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): open a result at its match; word its matches; name the root

[#12757](https://github.com/macro-inc/macro/pull/12757), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- `getRowClickFallbackLocation` returns the first content hit's location for any search entity that isn't email, a call (its snippet hit), or a channel message or thread.
- `rootsOfRepeatedNames` (`next-soup/core`) groups by name the listed items of the kinds Drive files: documents (not tasks), chats, folders, databases and forms. For each group, it keeps the root of every item at no folder, but only when the group spans more than one place. The Search list supplies the labels through a new `RootLocationProvider` in the entity layer, which the wide row reads beside where the folder crumb sits. Other lists provide nothing and are unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/entity/extractors-search/content-hits.test.tsx`
- `apps/web/src/features/next-soup/core/repeated-name-roots.test.ts`
- `apps/web/src/features/next-soup/utils.test.ts`

## Prior art

_not recorded_
