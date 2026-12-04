---
pr: 13068
title: "fix(search): keep Command K's highlighted search suggestion in view"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-suggestions.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): keep Command K's highlighted search suggestion in view

[#13068](https://github.com/macro-inc/macro/pull/13068), merged 2026-12-02.

## Symptom

Arrowing through Command K Search for suggestions could highlight a row clipped below the card.

## Root cause

The inline suggestion list did not have a height bound relative to its clipping ancestor or scroll its active row into view.

## Fix

Measure the space below the field in `soup-view-search-bar.tsx` and cap the inline menu at that height. Keep the highlighted row visible inside `search-operator-suggestions.tsx`.

## How it was found

_not recorded_

## Prevention

`universal-input/browser-test/global-search.browser.e2e.ts` checks each highlighted suggestion in a short Command K card.

## Prior art

None found.
