---
pr: 1234
title: "fix(search): name the customer beside a channel the Search page finds by their name"
date: 2026-12-12
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/create-search-state.ts"
  - "apps/web/src/features/soup/search/create-search-state.test.ts"
  - "apps/web/src/features/soup/search/create-search-state.ts"
  - "apps/web/src/features/soup/search/utils.ts"
  - "apps/web/src/lib/queries/channel/graphql.test.ts"
  - "apps/web/src/lib/queries/channel/graphql.ts"
  - "postmortems/2026/2026-12-12-pr1234-name-the-customer-beside-a-channel-the-search-page-finds-by-their-name.md"
severity: user-facing
source: written
---

# fix(search): name the customer beside a channel the Search page finds by their name

[#1234](https://github.com/macro-inc/macro-internal/pull/1234), opened 2026-12-12.

## Symptom

On the Search page, a channel found by an outside member's name showed no one beside its name. Cmd+K showed the person, and the Search docs promised both would.

## Root cause

`withMatchedMembers` in `features/soup/search/create-search-state.ts` takes a service hit's members from the local pool's row for the same channel, since the search service sends no members. Most of the pool's channel rows come from the channel directory (`directoryQuickAccessChannel`), which carries participants but not the server's outside members; only the recent cached channels carry them. So most channels had no names to show, though addresses still showed from participants. Cmd+K reads each hit's outside members from the cache by record key, so it never depended on the pool.

## Fix

The Search state reads outside members by key, in batches the cache accepts, for the service's channel hits whose pool row, if any, lacks them. Each channel is read once per mounted view, and a failed or early read asks again. The soup view passes a reader over the GraphQL cache host; other surfaces are unchanged.

## How it was found

The dev walk after the feature merged: a name match on the Search page showed no person, while Cmd+K did. The check on this PR's preview compared it with main in the same browser: main named no one for channels in the pool or out of it, and the preview named both.

## Prevention

Tests in `create-search-state.test.ts` cover the cases. A service hit outside the pool, or with a directory row in it, gets the name from the cache read. Pooled channels that have the list are never read, and each channel is read once. A failed or early read is asked again. The read follows the service's page, not the pool's size. `lib/queries/channel/graphql.test.ts` pins the 500-key batches.

## Prior art

- [#13616](https://github.com/macro-inc/macro/pull/13616) (`2026-12-04-pr13616-show-a-member-s-address-beside-a-channel-s-name.md`): a member label added to one of Search's lists never reached the rows. Label every list `createSearchState` returns, and test those lists.
- [#9029](https://github.com/macro-inc/macro/pull/9029) (`2026-10-28-pr9029-keep-matching-channels-visible-and-prioritized.md`): Quick Access holds a cached subset of channels; treating it as complete hid matches.
- [#13097](https://github.com/macro-inc/macro/pull/13097) (`2026-12-02-pr13097-ask-the-search-service-when-cmd-k-s-cache-is-late.md`): rows from the search service need the fields local rows carry.
- [#842](https://github.com/macro-inc/macro-internal/pull/842) (`2026-12-11-pr842-list-one-page-of-the-channels-a-name-search-matches.md`): Search caps channel name matches; a per-hit cache read must stay bounded.
