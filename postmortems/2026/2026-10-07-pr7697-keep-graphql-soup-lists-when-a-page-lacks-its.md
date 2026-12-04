---
pr: 7697
title: "fix(soup): keep GraphQL Soup lists when a page lacks its soup payload"
date: 2026-10-07
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.ts"
severity: user-facing
source: backfilled
---

# fix(soup): keep GraphQL Soup lists when a page lacks its soup payload

[#7697](https://github.com/macro-inc/macro/pull/7697), merged 2026-10-07.

## Symptom

The Chat → **Threads** tab sidebar showed **"Couldn't load conversations."** and stayed broken.

Prod frontend logs for the reporting user (build `c95ecc54`, Chrome) show this error firing repeatedly while the tab loads:

```
CombinedError: [Network] Cannot read properties of undefined (reading 'items')
  at deriveSelectedData → buildResult → emit → handlePageUpdate   (graphqlOperation: Soup)
```

One page of the GraphQL Soup infinite query came back with `data.user` but no `data.user.soup`. The query's `select` runs over **every** loaded page. It called `page.user.soup.items`, threw, and the observer turned the whole query into an error state with no next page. The Threads rail derives its channels from that query, so the list emptied and showed the error.

The rail auto-pages up to five 100-thread pages, so it is far more exposed to this than the main "All threads" pane (a single 20-item page), which kept working.

## Root cause

_not recorded_

## Fix

In `createGraphqlSoupAstItemsQuery`, a page without a `soup` payload is treated as not loaded:
- `select` skips it when building entities and records.
- `getNextPageParam` returns no cursor for it.

The other pages keep rendering, and the list recovers when that page gets a full result.

## How it was found

_not recorded_

## Prevention

- New regression test in `items.test.ts`. Before the fix it failed with the exact prod message (`[Network] Cannot read properties of undefined (reading 'items')`). Now it confirms the other pages stay rendered, there is no error, and the list recovers.
- `vitest` across `lib/queries/soup/graphql`, `lib/urql-solid`, and `features/channels-view`: 366 tests pass.
- `just check` and `bun run check` (tsc and biome) pass.
- Browser, local stack with `VITE_ENABLE_GRAPHQL_SOUP=true` and 300 seeded threads across 10 channels: the Threads rail lists all conversations, filtering by a conversation and back to All threads works, and the console shows no errors.

[Threads rail loaded](https://cursor.com/agents/bc-aa0af18f-60ff-4048-830a-5680dcd1a036/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fthreads-rail-loaded.png)

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-aa0af18f-60ff-4048-830a-5680dcd1a036?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-aa0af18f-60ff-4048-830a-5680dcd1a036&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
