---
pr: 12591
title: "fix(search): let open suggestions take arrows, Enter, Tab and Escape"
date: 2026-12-01
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/core/search-operator-completions.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-keys.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "apps/web/src/features/universal-input/browser-test/operator-suggestions.browser.e2e.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): let open suggestions take arrows, Enter, Tab and Escape

[#12591](https://github.com/macro-inc/macro/pull/12591), merged 2026-12-01.

## Symptom

Search suggestion arrows moved the caret as well as the highlight. Enter could discard a partial value and Tab could leave suggestions open. Command K hotkeys could act on its outer results first.

## Root cause

Suggestion key handling ran inside the field after document-level shortcuts and did not consistently prevent native key behavior.

## Fix

In `soup-view-search-bar.tsx`, an open suggestion list handles its keys in window capture before document hotkeys. Arrows move the highlight without moving the caret, and Enter, Tab, or Escape handle selection or dismissal from the field.

## How it was found

_not recorded_

## Prevention

`searchbar-input-keys.test.tsx` and `search-operator-completions.test.ts` cover suggestion handling and whole operator values.

## Prior art

- [#12487](https://github.com/macro-inc/macro/pull/12487): Changed the Command K Search for field's submission keys.
