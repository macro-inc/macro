---
pr: 842
title: "fix(search): list one page of the channels a name search matches"
date: 2026-12-11
area: "search"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/next-soup/soup-view/create-search-state.ts"
  - "apps/web/src/features/next-soup/soup-view/featured-search-results.test.ts"
  - "apps/web/src/features/next-soup/soup-view/featured-search-results.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/features/soup/search/create-search-state.test.ts"
  - "apps/web/src/features/soup/search/create-search-state.ts"
  - "apps/web/src/features/soup/search/utils.ts"
  - "docs/agent-guide/search.md"
  - "postmortems/2026/2026-12-11-pr842-list-one-page-of-the-channels-a-name-search-matches.md"
severity: user-facing
source: written
---

# fix(search): list one page of the channels a name search matches

[#842](https://github.com/macro-inc/macro-internal/pull/842).

## Symptom

For someone in more than 10,000 channels, one letter in Search with `type:channel` listed every channel whose name held that letter, and the view stopped responding. Search could then show the app's error screen ("Maximum call stack size exceeded"). On a local stack with 11,584 channels, a one-letter search blocked the page for 1.1–2.4 s and a two-letter one for up to 5 s.

## Root cause

Three choices that were each fine for a few hundred channels added up:

- The shared search state (`soup/search/create-search-state.ts`) cut other kinds of name match to three but kept every channel match.
- A search narrowed to one type lists every match without folding, by design.
- Search reads a list row for each listed name match. `featuredRowsSoupInput` built one id filter from all of them.

So one letter highlighted, listed and read about 11,600 channels per keystroke. The read's filter became a chain of about 11,600 `or` terms. `collectOperands` in `filter-ast.ts` regroups such a chain by recursing once per term, which overflowed the stack. When it didn't overflow, the server refused the read for its node count. The search service itself answered in tens of milliseconds.

## Fix

The search state keeps at most 100 channels among its name matches, the search service's page size. It keeps the ones Search's best matches would rank first: the ranking scores every name match alike, so cutting the ranked list would drop the best names. The ordering moved to `orderByNameMatch` in `soup/search/utils.ts`, so the limit and the best matches agree.

The service's pages list the rest as the list scrolls. Unfiltered Search folds the service's rows of matched chats too (`foldedChats`), so they stay behind its "more chats" row. The highlight pass and the row read now see at most 100 channels.

## How it was found

A user report from the desktop app. The freeze and the crash were reproduced on a local stack seeded with 11,584 channels for one account, and measured with a long-animation-frame observer before and after.

## Prevention

`create-search-state.test.ts` searches 250 and 500 channels and expects 100 listed in the ranking's order, the best name kept and every match still reported. It also checks that a matching DM and a channel outrank group chats for the 100. `featured-search-results.test.ts` covers the fold of the service's matched chats. These tests fail without the change.

## Prior art

- [#12087](https://github.com/macro-inc/macro/pull/12087): Search led with three best matches and folded the other chats, but a type filter still listed every match.
- [#10741](https://github.com/macro-inc/macro/pull/10741): featured name matches under a type filter, the path that listed every channel.
- [#13114](https://github.com/macro-inc/macro/pull/13114): read featured rows by id, sized by the number of matches.
- [#12092](https://github.com/macro-inc/macro/pull/12092): the entity picker froze on about 5,400 channels for the same reason, an unbounded list built per keystroke.
