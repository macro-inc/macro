---
pr: 1248
title: "fix(search): show who in a channel matched on a phone's full-text search results"
date: 2026-12-12
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/command/queries/mobile-full-text-search.test.ts"
  - "apps/web/src/features/command/queries/mobile-full-text-search.ts"
  - "apps/web/src/features/entity/bulk-edit/components/EntityActionSelection.tsx"
  - "apps/web/src/features/entity/components/EntitySelectionBadge.tsx"
  - "apps/web/src/features/entity/extractors/entity-title.tsx"
  - "apps/web/src/features/next-soup/soup-view/create-search-state.ts"
  - "apps/web/src/features/soup/search/channel-members.test.ts"
  - "apps/web/src/features/soup/search/channel-members.ts"
  - "apps/web/src/features/soup/search/context.tsx"
  - "apps/web/src/features/soup/search/create-search-state.test.ts"
  - "apps/web/src/features/soup/search/create-search-state.ts"
  - "postmortems/2026/2026-12-12-pr1248-show-who-in-a-channel-matched-on-a-phones-full-text-search-results.md"
severity: user-facing
source: written
---

# fix(search): show who in a channel matched on a phone's full-text search results

[#1248](https://github.com/macro-inc/macro-internal/pull/1248), opened 2026-12-12.

## Symptom

On a phone, Search's full-text results showed no one beside a channel found by a member's address or by a customer's name, address or company. Desktop Search and Cmd+K did.

## Root cause

The phone's full-text searches (`features/command/queries/mobile-full-text-search.ts`) built their `createSearchState` without the member sources the label is worked out from: no local pool (participants), no viewer, and no read of the channels' outside members. The search service's hits carry no members, so `withMatchedMembers` had nothing to name.

Once it had them, the narrow row still hid most of the label: `Entity.Title` drew the name and the member in one truncating span, so on a 390 px phone a support channel's long name cut the member to its first letter. Every row that draws the member inline (the phone's rows, narrow desktop splits, Cmd+K) did the same; only the wide row gives the member its own span.

## Fix

`MobileFullTextResults` passes the phone's searches the sources desktop Search uses: the app-wide search pool, held without marking it searching, the viewer, and the by-key cache read of outside members. The typed search matches names without its operators. The pooled-members map became a lazy memo, built only once a channel result needs it. `Entity.Title` draws the member in its own span, as the wide row does: the name truncates first and the member keeps up to a third of the row. Selection badges, which have no room or use for it, leave the member out.

## How it was found

Code reading during the desktop fix (#1234): the phone's search state passed none of the member sources. The truncated member showed up in the dev check of this PR's preview at phone width.

## Prevention

`mobile-full-text-search.test.ts` checks that both phone searches pass the sources on and match names without operators. `MobileSearchResults.test.tsx` checks that the results component passes the viewer and the shared member read, and `channel-members.test.ts` that its pool hold never marks the pool searching. `create-search-state.test.ts` labels service channels with local search off, as the phone runs.

## Prior art

- [#1234](https://github.com/macro-inc/macro-internal/pull/1234) (`2026-12-12-pr1234-name-the-customer-beside-a-channel-the-search-page-finds-by-their-name.md`): desktop Search's service hits had no outside members to name. The same by-key read fixes it here.
- [#13616](https://github.com/macro-inc/macro/pull/13616) (`2026-12-04-pr13616-show-a-member-s-address-beside-a-channel-s-name.md`): a member label reaches only the lists that get it. Give every surface that renders search rows its sources.
