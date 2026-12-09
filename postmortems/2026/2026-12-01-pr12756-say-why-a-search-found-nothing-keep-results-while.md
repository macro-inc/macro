---
pr: 12756
title: "fix(search): say why a search found nothing; keep results while loading"
date: 2026-12-01
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "apps/web/src/features/next-soup/core/search-unmatched.test.ts"
  - "apps/web/src/features/next-soup/core/search-unmatched.ts"
  - "apps/web/src/features/next-soup/soup-view/create-search-state.ts"
  - "apps/web/src/features/next-soup/soup-view/empty-states.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/empty-states.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/next-soup/soup-view/search-empty-state.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/soup/search/create-search-state.test.ts"
  - "apps/web/src/features/soup/search/create-search-state.ts"
  - "apps/web/src/lib/i18n/locales/en/search-results.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): say why a search found nothing; keep results while loading

[#12756](https://github.com/macro-inc/macro/pull/12756), merged 2026-12-01.

## Symptom

Typing another query in desktop Search temporarily removed the previous results, and an empty search did not explain unmatched operator values.

## Root cause

The list reset service results while the next query debounced and loaded. The empty-state path had no operator-specific mismatch explanation.

## Fix

Search retains the last results until the next query answers and displays a Searching row. `search-unmatched.ts` resolves unmatched operator values for the empty state, including suggested alternatives where available.

## How it was found

_not recorded_

## Prevention

`search-unmatched.test.ts`, `empty-states.test.tsx`, and `features/soup/search/create-search-state.test.ts` cover operator feedback and held results.

## Prior art

- [#12726](https://github.com/macro-inc/macro/pull/12726): The same Search changes in the earlier PR replaced by this one.
