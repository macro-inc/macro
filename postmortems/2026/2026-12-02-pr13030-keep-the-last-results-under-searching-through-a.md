---
pr: 13030
title: "fix(search): keep the last results under Searching... through a type: change"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/create-search-state.ts"
  - "apps/web/src/features/next-soup/soup-view/first-row-focus.test.ts"
  - "apps/web/src/features/next-soup/soup-view/first-row-focus.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "apps/web/src/features/soup/search/create-search-state.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): keep the last results under Searching... through a type: change

[#13030](https://github.com/macro-inc/macro/pull/13030), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

The desktop Search view keeps the last search's results on screen under **Searching…** while the next search loads (`keepRowsWhileSearching`). Changing `type:` broke that in two ways.

- **The list emptied on the first keystroke.** `baseEntities` filtered every row by the operators just typed, so the kept rows of `type:folder birds` vanished once `type:doc` was typed.
- **Then it went blank.** Once the new request was out, the generic loading block (`source.isFetching() && !rows().length`) took over from the Searching… line. On dev the list was blank for up to 1.7 s; the block's spinner fades in only after 500 ms. The same happened to a first search typed into an empty field.

Search now reads on through pages that come back empty with a cursor (`has:attachment` alone). A new search whose first pages hold none of its rows counted as current at its first empty page, so the kept rows dropped and the list was blank until the read-on found a row or stopped short (about 3.5 s with dev data for `type:folder birds` → `has:attachment`).

Keeping the last search's rows on screen had a gap of its own, for word changes too. The highlight stayed on the last search's first row, so Enter (from the field, then on the list) or ArrowDown then Enter pressed while the next search loaded opened the previous search's top item.

## Fix

- `soup-view-context.tsx`:
  - `foundWith` records the operators of the search whose service rows are current. A current search is one whose debounce has settled, that isn't pending, and that isn't placeholder data. A cached search refetching in the background counts as current.
  - It records them in an effect, after solid-query has taken in the update that changed the search. At the debounce edge, a memo could read the query before it switched keys.
  - Rows still kept from the last search are filtered by its operators. Everything else, including the name matches for the new text, goes by the new operators.
  - Once the new rows are current, everything goes by the new operators at once, before the effect runs.
  - The shared search state now exposes `isServiceDebounceSettled`. A refetch or next page of the old search that is still in flight during the debounce therefore doesn't count as the new search's rows.
- Read-on: `readsOnWithoutRows()` is true while the Search view reads on with no service rows. Then, for a request other than the one whose rows are on screen (`foundScope`, the read-on's scope: the text the service gets, the bound filters and the list input, recorded with `foundWith` once a search is current, so it holds with search operators off too), `shownServiceRows` holds the previous rows, `searchResultsCurrent` stays false (so they stay kept and filtered by their own operators), and the context reports the search service as loading. The list's `isFetchingNextPage` is false while no rows are found, so the pages read for a search with no rows aren't shown as more of a list. The read-on block moved above `items`, which now reads it.
- `soup-view.tsx`: in the Search view, the generic loading block yields to the existing Searching… line while the search service loads or local matches settle. Other views keep the loading block.
- Kept rows and the keyboard:
  - `soup-view-context.tsx` exposes `isKeptSearchRow(id)`. It is true for the last search's service rows while the next one isn't current, except the new text's settled name matches.
  - The Enter and Shift+Enter hotkeys skip such a row.
  - `first-row-focus.ts`: when the new search settles with the focus unset or still where the search change placed it, the focus goes to the new first row, whether or not the keyboard is in the list.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/first-row-focus.test.ts`
- `apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx`
- `apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts`

## Prior art

_not recorded_
