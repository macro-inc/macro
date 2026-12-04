---
pr: 13535
title: "fix(search): list suggestions above the results instead of over them"
date: 2026-12-04
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/universal-input/browser-test/fixture.tsx"
  - "apps/web/src/features/universal-input/browser-test/operator-suggestions.browser.e2e.ts"
  - "docs/agent-guide/search.md"
  - "postmortems/2026/2026-12-04-pr13535-list-suggestions-above-the-results-instead-of-over-them.md"
severity: user-facing
source: written
---

# fix(search): list suggestions above the results instead of over them

[#13535](https://github.com/macro-inc/macro/pull/13535), merged 2026-12-04.

## Symptom

In the Search view, the suggestions for a typed word (operators, values, people) opened over the first results and stayed while results loaded. A click on a first-row result closed the suggestions and opened nothing; it took a second click.

## Root cause

The Search view drew its suggestion rows as a floating top-layer menu (`floatingSuggestions`) anchored under the field, inside a transparent wrapper as wide as the field. The menu covered the first results, and a press anywhere on them landed on the wrapper rather than the result.

## Fix

`SoupView` keeps a slot between its header and the list, and the field mounts its rows there (`suggestionsHost`), in the page's flow, as Mail lists its suggestions. A press that takes focus from the field keeps the rows until its click is over, so the results don't move up under the pointer mid-click. The floating menu is removed; Command K keeps its rows under its field.

## How it was found

Reported against the Search view, then reproduced on dev: the menu covered the first six results, and a press at a result's centre hit the wrapper.

## Prevention

Browser tests in `operator-suggestions.browser.e2e.ts` check the following:
- the rows sit above the first result, and a click opens it;
- a mouse press, a right-button press and a touchscreen tap on a result each open it.
On main, the first two fail.

## Prior art

- [#12149](https://github.com/macro-inc/macro/pull/12149) `postmortems/2026/2026-11-25-pr12149-show-the-search-field-s-operator-suggestions-over.md`: it moved the rows into a floating layer to escape the header's clipping, and that layer is what covered the results. The fix has to keep the rows outside the header's clip, which the in-page slot does.
- [#13068](https://github.com/macro-inc/macro/pull/13068) `postmortems/2026/2026-12-02-pr13068-keep-command-k-s-highlighted-search-suggestion-in.md`: Command K's rows are capped to the room below its field; kept as is for Command K.
- [#12591](https://github.com/macro-inc/macro/pull/12591) `postmortems/2026/2026-12-01-pr12591-let-open-suggestions-take-arrows-enter-tab-and.md`: open rows take their keys in window capture; unchanged, so Escape still closes them first.
