---
pr: 12188
title: "fix(search): start a new word after a picked search suggestion"
date: 2026-11-25
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/mobile/MobileSearchStarters.tsx"
  - "apps/web/src/features/next-soup/core/search-operator-completions.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/universal-input/browser-test/operator-suggestions.browser.e2e.ts"
severity: user-facing
source: enriched
---

# fix(search): start a new word after a picked search suggestion

[#12188](https://github.com/macro-inc/macro/pull/12188), merged 2026-11-25.

## Symptom

Typing after selecting a desktop search operator value could join the next word to it and break the query.

## Root cause

The search bar inserted the suggestion without a separator, and its whitespace style collapsed a trailing space.

## Fix

`soup-view-search-bar.tsx` appends a space after completed values and preserves it with `white-space: pre`. Selecting a bare operator still leaves the caret ready for its value.

## How it was found

_not recorded_

## Prevention

`operator-suggestions.browser.e2e.ts` types after click and Enter selections in Search and Cmd+K.

## Prior art

None found.
