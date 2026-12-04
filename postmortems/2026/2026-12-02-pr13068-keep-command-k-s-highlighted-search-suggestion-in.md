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
source: backfilled
---

# fix(search): keep Command K's highlighted search suggestion in view

[#13068](https://github.com/macro-inc/macro/pull/13068), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`SearchbarInput` keeps its rows inline when it sits in a dialog (`floatingSuggestions` is off there, so the rows stay inside the dialog's scope). For those inline rows it now measures the room below the field, down to the nearest ancestor that clips overflow (inside its padding), or to the window. The value has a floor of about three rows, and the measurement is taken again as the rows change and on resize. `SearchOperatorSuggestions` takes that as a `maxHeight` and scrolls past it, and keeps its highlighted row in view when the arrows move it (`scrollIntoView` with `block: 'nearest'`). The list is fitted to the visible room, so only the list scrolls, and the field and the card stay where they are. Rows get `shrink-0` so they keep their height inside a capped list.

I chose scrolling inside the card over letting the list run past it. A portal outside the dialog would leave the dialog's scope for focus and outside clicks, which is why dialogs keep the rows inline today.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts`

## Prior art

_not recorded_
