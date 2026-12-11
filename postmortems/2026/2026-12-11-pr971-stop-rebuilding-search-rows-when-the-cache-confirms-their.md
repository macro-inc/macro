---
pr: 971
title: "fix(search): stop rebuilding search rows when the cache confirms their read states"
date: 2026-12-11
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/search.ts"
  - "apps/web/src/lib/queries/soup/search-read-state.ts"
  - "apps/web/src/lib/queries/soup/search-read-state.test.ts"
  - "postmortems/2026/2026-12-11-pr971-stop-rebuilding-search-rows-when-the-cache-confirms-their.md"
severity: user-facing
source: written
---

# fix(search): stop rebuilding search rows when the cache confirms their read states

[#971](https://github.com/macro-inc/macro-internal/pull/971).

## Symptom

Scrolling a long Search list still stalled on pages that held mail: each such
page froze the list a second time just after its rows appeared, and the
freezes grew as more results loaded.

## Root cause

After a page lands, `followSearchReadStates` reads the cache's read state of
every listed thread, so its map grows with each page. The map was an input of
the query options, so each new map made new options. solid-query wrote the
whole result back into its store, and TanStack ran the new `select`. With
solid-query's structural sharing off, every row came back as a new object, so
the Search pipeline and the soup store's `setRows` reconcile ran a second time
for the page. Almost always nothing had changed: the cache held the states
each page had just recorded at fetch time. The earlier fix assumed this second rebuild
happened only when a thread's read state differed
([#908](https://github.com/macro-inc/macro-internal/pull/908)). A logpoint run on dev showed
it on every page with cached mail, with no row swapped. A real change rebuilt
twice: once for the change, and again when `forgetMovedReadStates` rewrote the
pages without the old record.

## Fix

`keepRowsAcrossReadStates` builds a search's rows and follows the cache's
latest read states. It keeps the rows it last built while the pages list the
same results and the cache replaces the same rows' states, the per-thread rule
`withCachedReadStates` applies. `useSearchSoupQuery` changes the query options
only when `follow` reports that the new states change those rows, so a page
rebuilds the list once and a real read-state change rebuilds it once.

## How it was found

Long-animation-frame and CPU profiles of scrolling a long Search list on dev
put a repeating block of store reconcile and the Search row pipeline after each
page. Non-pausing logpoints on the read-state functions then showed a second
`setRows` after every read-state follow, with no row swapped. After the rows
were kept, the remaining read-state frames were solid-query's deep `unwrap` of
the whole result on each options change.

## Prevention

`search-read-state.test.ts` drives a real `InfiniteQueryObserver` with
structural sharing off and `forgetMovedReadStates` wired. It counts the rows
built and the options changes: one build per page and no new options while the
cache confirms the recorded states, and one of each when the cache changes a
listed thread's state. A change to one row's read state still rebuilds the
whole list; patching that row in place needs the shared soup store or row layer.

## Prior art

- [#908](https://github.com/macro-inc/macro-internal/pull/908) (stop rebuilding the whole list on every page read): removed the page
  loader's rebuilds and left this one, which it took to happen only on a real
  read-state change.
- [#13694](https://github.com/macro-inc/macro/pull/13694) (show a mail's current read state in search results): added the
  read-state follow; the kept rows keep its rule that the cache replaces a row
  only once it has moved off the page's recorded state.
- [#13492](https://github.com/macro-inc/macro/pull/13492) (stop rebuilding every event chip while the cache backfills): the same
  solid-query pattern in calendar; with structural sharing off, an unchanged
  result has to be returned as the same reference.
- [#13020](https://github.com/macro-inc/macro/pull/13020) (keep a result's matches from every page): added the
  `mergeRepeatedEntities` step the kept rows come from.
