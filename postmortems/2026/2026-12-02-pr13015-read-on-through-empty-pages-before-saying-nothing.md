---
pr: 13015
title: "fix(search): read on through empty pages before saying nothing was found"
date: 2026-12-02
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/soup-view/search-further.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/search-further.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/lib/i18n/locales/en/search-results.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): read on through empty pages before saying nothing was found

[#13015](https://github.com/macro-inc/macro/pull/13015), merged 2026-12-02.

## Symptom

Desktop Search could say No results when its first page was empty even though later pages contained matches.

## Root cause

The next-page trigger depended on scrolling, but an empty first page rendered without a scrollable list.

## Fix

Read ahead through a bounded number of empty pages and offer Search further if more remain. Show No results only once the cursor is exhausted.

## How it was found

_not recorded_

## Prevention

Cover empty-page continuation in `apps/web/src/features/next-soup/soup-view/search-further.test.tsx` and `soup-view-context.mount.test.tsx`.

## Prior art

None found.
