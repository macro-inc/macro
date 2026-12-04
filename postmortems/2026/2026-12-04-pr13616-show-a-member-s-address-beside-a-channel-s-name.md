---
pr: 13616
title: "fix(search): show a member's address beside a channel's name in Search"
date: 2026-12-04
area: "search"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/soup/search/create-search-state.ts"
  - "apps/web/src/features/soup/search/create-search-state.test.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx"
  - "apps/web/src/features/entity/extractors/entity-title.tsx"
  - "apps/web/src/features/entity/composed/list-entity/channel.tsx"
  - "apps/web/src/features/entity/types/search.ts"
  - "apps/docs/product/search.mdx"
  - "docs/agent-guide/search.md"
  - "postmortems/2026/2026-12-04-pr13616-show-a-member-s-address-beside-a-channel-s-name.md"
severity: user-facing
source: written
---

# fix(search): show a member's address beside a channel's name in Search

[#13616](https://github.com/macro-inc/macro/pull/13616), merged 2026-12-04.

## Symptom

Searching an email address in Search listed the channels that person is in, but a channel whose name doesn't show the person had no address beside its name, though the customer docs and the agent guide said it would.

## Root cause

[#13494](https://github.com/macro-inc/macro/pull/13494) added the address (`search.memberAddress`) in `createSearchState`, on its merged `data` list only. The Search view never reads `data`: `soup-view-context.tsx` builds its rows from `localFuzzyResults` and `serviceSearchResults`, which carried no address. The test checked `data`, so it passed.

## Fix

`createSearchState` adds the address to both lists it returns, and `data` merges those, so every surface reads the same rows. The helper keeps each list's row type and returns the same objects for searches without `@`.

Once the address reached the rows, a wide channel row with a latest message still cut it off: its name column is 10rem, so the address after the name was truncated away. That row now draws the address in its own slot after the name column, before the message.

## How it was found

The dev check after #13494's deploy: the DOM of the Search row for a channel found by a member's address had no address in it. The truncated address showed up on this PR's preview.

## Prevention

A mount test of the Search view's context checks its own rows carry the address, and a state test checks both lists it builds them from; both fail without the change. The agent guide now says where the address is set and why the Search view needs it there.

## Prior art

- [#13114](https://github.com/macro-inc/macro/pull/13114): featured channels on Search showed only local name data because `soup-view-context.tsx` built them from the local matches, not the Soup rows; the Search view builds its own rows.
- [#826](https://github.com/macro-inc/macro/pull/826) (`postmortems/2026/2026-01-07-pr826-search-name-highlight-for-local-source.md`): merging local and service results dropped the local name highlight; a per-row `search` field needs a rule where the lists combine.
- [#2740](https://github.com/macro-inc/macro/pull/2740) (`postmortems/2026/2026-04-21-pr2740-render-name-highlight-when-not-on-first-result.md`): a highlight set on one result was read from another.
