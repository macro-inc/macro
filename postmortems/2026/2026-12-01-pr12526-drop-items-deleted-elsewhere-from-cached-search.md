---
pr: 12526
title: "fix(search): drop items deleted elsewhere from cached search results"
date: 2026-12-01
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/graphql/search-result-deletions.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/index.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "docs/agent-guide/soup-live-updates.md"
severity: user-facing
source: backfilled
---

# fix(search): drop items deleted elsewhere from cached search results

[#12526](https://github.com/macro-inc/macro/pull/12526), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Search's server results (Drive and Soup search, the Search view) are cached per query by TanStack Query, outside the normalized cache, and only the app's own delete removed an item from them. When a document was trashed in another client or through the API, an open client received the realtime deletion and dropped the record from its normalized cache. Its cached search results still listed the document, under the name it had, until the query refetched, up to five minutes later (the default stale time). Typing the same query again in that window showed the trashed document, and not a replacement created with its old name.

## Fix

- `dropDeletedSearchResults` (`queries/soup/graphql/search-result-deletions.ts`) runs on every `soupUpdates` batch, beside the call and Mail list handlers. It removes each `GraphqlCacheDeletion` entity from cached search results, matched by type and id as the own-delete path does.
- It does not cancel searches in flight, as the own-delete path does: a deletion the server already made has no optimistic state to protect, and a search the person is typing would be left unanswered. A search still loading when the deletion arrives may have read its answer before the deletion, and a next page is joined to the pages the search held when it started. So each search that was loading loses the item again once it has loaded, through a query-cache listener that ends when those searches settle.
- `removeSearchEntities` is split. `dropSearchEntities` does the pruning; `removeSearchEntities` keeps cancelling searches and returning the rollback around it. A search with nothing to remove is now left as it is, on both paths: rewriting it stamped it fresh and cleared a pending invalidation, so a search marked stale by another change stopped refetching.
- The Soup live-updates agent guide now says that deletions also reach cached search results.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts`

## Prior art

_not recorded_
