---
pr: 12237
title: "fix(search): list a channel's items for in:# with no other words"
date: 2026-11-25
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/core/search-operator-filters.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.ts"
  - "apps/web/src/features/next-soup/core/search-query.ts"
severity: user-facing
source: backfilled
---

# fix(search): list a channel's items for in:# with no other words

[#12237](https://github.com/macro-inc/macro/pull/12237), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Searching `in:#launch` with no other words listed nothing. With no word the Search view lists through its feed, and `in:#` leaves two kinds (channels and calls), so the compile fell back to every kind. The feed request carried the channel's id for channels and calls but no filter for documents, email, chats or folders, its first page filled with those kinds, and the view, which keeps only channels and calls, dropped them all. A single `type:` keeps the feed to its kind through that kind's seed; before the Search field read operators, the In filter sat under the Channels type and listed the picked channels this way.

When the operators leave several kinds, `searchOperatorQuery` now keeps the feed to them together: a target is shut where every one of those kinds' seeds shuts it (`searchIndexesFilters` in `next-soup/core/search-query.ts`). `in:#launch` alone lists the channel, as the In filter did, and other operator sets spanning kinds (`tag:` alone, `type:task OR type:doc`) stop paging through kinds the view then drops. The same narrowing reaches the search service's request for an opener's bound tokens (for example a bound `in:#"Ana Lima"` beside a word now sends the other kinds' ids as match-nothing), which only leaves out rows the view already dropped.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/core/search-operator-filters.test.ts`

## Prior art

_not recorded_
