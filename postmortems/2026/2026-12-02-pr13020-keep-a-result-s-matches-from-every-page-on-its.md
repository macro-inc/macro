---
pr: 13020
title: "fix(search): keep a result's matches from every page on its one row"
date: 2026-12-02
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/universal-input/browser-test/global-search-service-fixture.ts"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "apps/web/src/features/universal-input/browser-test/mobile-input.browser.e2e.ts"
  - "apps/web/src/lib/queries/soup/search.test.tsx"
  - "apps/web/src/lib/queries/soup/search.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): keep a result's matches from every page on its one row

[#13020](https://github.com/macro-inc/macro/pull/13020), merged 2026-12-02.

## Symptom

Results spread across multiple search pages could lose content matches. Search and Mail retained different copies of the same result.

## Root cause

The selector in `useSearchSoupQuery` flattened pages without merging repeated result IDs and left deduplication to consumers.

## Fix

Merge rows by type and ID in `search.ts`, preserving the first position, joining distinct content hits, and retaining name and sender highlights.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/soup/search.test.tsx` and universal-input desktop and mobile browser tests cover retaining matches across pages.

## Prior art

None found.
