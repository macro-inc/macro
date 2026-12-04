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
source: enriched
---

# fix(search): open a result at its match; word its matches; name the root

[#12757](https://github.com/macro-inc/macro/pull/12757), merged 2026-12-01.

## Symptom

Opening a document result could land above its match. Match toggles were unclear and same-named results at the Drive root could lack a location label.

## Root cause

The search target fallback was limited to calls and agent sessions, while generic folding and location rendering omitted Search-specific context.

## Fix

Search uses the first content hit as a fallback destination while preserving specialized email and channel targets. `CollapsibleList.tsx` accepts a translated collapse label, and wide rows show a root location to distinguish repeated names.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/utils.test.ts`, `core/repeated-name-roots.test.ts`, and `apps/web/src/features/entity/extractors-search/content-hits.test.tsx` cover targets, locations, and match labels.

## Prior art

None found.
