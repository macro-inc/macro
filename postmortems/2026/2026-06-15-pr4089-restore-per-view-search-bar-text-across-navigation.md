---
pr: 4089
title: "fix(search): restore per-view search bar text across navigation"
date: 2026-06-15
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/tests/e2e/local-search-state.spec.ts"
severity: user-facing
source: enriched
---

# fix(search): restore per-view search bar text across navigation

[#4089](https://github.com/macro-inc/macro/pull/4089), merged 2026-06-15.

## Symptom

Going back to a Soup search after opening a result or switching sidebar views cleared
the view's query text.

## Root cause

After the provider moved to the split panel, `SoupView` restored filters and predicates
from history but initialized text only from props.

## Fix

`js/app/packages/app/component/next-soup/soup-view/soup-view.tsx` reads `search.text`
from the current history entry. It uses the initial search prop when no text is saved.

## How it was found

_not recorded_

## Prevention

`js/app/tests/e2e/local-search-state.spec.ts` covers query restoration after opening a
result and after navigating to a different sidebar view.

## Prior art

- [#3906](https://github.com/macro-inc/macro/pull/3906): Moves view provider state to the split panel.
- [#3935](https://github.com/macro-inc/macro/pull/3935): Also participates in the provider move that changed the search signal's lifetime.
- [#1415](https://github.com/macro-inc/macro/pull/1415): Also restores view state when returning to Soup.
