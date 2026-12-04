---
pr: 12750
title: "fix(search): land ArrowDown on the first result; keep the arrowed row"
date: 2026-12-01
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/components/view-shell/list-search-keys.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-keys.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/next-soup/soup-view/first-row-focus.test.ts"
  - "apps/web/src/features/next-soup/soup-view/first-row-focus.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): land ArrowDown on the first result; keep the arrowed row

[#12750](https://github.com/macro-inc/macro/pull/12750), merged 2026-12-01.

## Symptom

In desktop Search, ArrowDown could blur the field without selecting a result. Later results could also reset the row the user had reached.

## Root cause

The field did not hand focus to the list, and featured-row changes always reset focus to the top.

## Fix

Use `goToFirstRow` from the search field when a result is available. Track the initially focused row in `first-row-focus.ts` so regrouping preserves deliberate keyboard navigation.

## How it was found

_not recorded_

## Prevention

Added navigation coverage in `searchbar-input-keys.test.tsx` and `first-row-focus.test.ts`.

## Prior art

None found.
