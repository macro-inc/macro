---
pr: 11373
title: "fix(search): list a first-time view first in Cmd+K at once"
date: 2026-11-19
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/history/graphql.ts"
  - "apps/web/src/lib/queries/history/history.ts"
  - "apps/web/src/lib/queries/history/tests/cached-view.test.tsx"
  - "apps/web/src/lib/queries/history/tests/graphql.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/history-view.graphql"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(search): list a first-time view first in Cmd+K at once

[#11373](https://github.com/macro-inc/macro/pull/11373), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Empty Cmd+K lists recent documents, chats and Drive folders from cached history. Cached history is the GraphQL cache's own search, ordered by each record's `viewedAt` (then `updatedAt`) and cut at 500. When an item is opened, the server records the view, but publishes no event for it, so the cache learns the new `viewedAt` only when it next rehydrates that item. Until then the open's optimistic stamp updated only the REST Soup cache and the recently-viewed overlay. That overlay reorders rows already in the history list, so:

- an item outside the cached history (never viewed, or last viewed long ago) was missing from empty Cmd+K after it was opened;
- when it did appear, it arrived after the menu's first paint and moved the other rows.

## Fix

- **The history upsert stamps the cache.** When `useUpsertToHistoryMutation` sends a view of a document, chat or Drive folder, it also writes `viewedAt` (now) onto the item's cached record. The write is a local `soupUpdates` patch, the pattern entity appearance already uses for field patches. The cache's own projection then lists the item first, so the list is still derived from the cache, with no side list.
- **A record the cache does not hold is loaded by id**, once the upsert has succeeded, then stamped. The new `HistoryViewItem` query selects the existing History fragments, the fields cached history reads. This covers an item that is not in the cache yet, such as a cold session before backfill reaches it.
- **History is reread only when the item was not listed.** An open of an item already in the list keeps the overlay and costs no read. A first-time view costs one local history read, plus one Soup request when the record had to be loaded.
- The stamp runs alongside the POST, so the item is listed at once. A failed upsert loads nothing. An item already stamped is not rolled back; the REST Soup stamp behaves the same way.

All callers of the history upsert get this: Drive and block opens through `track()`, plus the create flows (task composer, universal input, compose, Linear import), which already record a view.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/history/tests/cached-view.test.tsx`
- `apps/web/src/lib/queries/history/tests/graphql.test.ts`

## Prior art

_not recorded_
