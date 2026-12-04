---
pr: 13114
title: "fix(search): show list properties on featured channels, chats and folders"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/queries/featured-documents.test.ts"
  - "apps/web/src/features/next-soup/queries/featured-documents.ts"
  - "apps/web/src/features/next-soup/queries/featured-rows.test.ts"
  - "apps/web/src/features/next-soup/queries/featured-rows.ts"
  - "apps/web/src/features/next-soup/soup-view/featured-search-results.test.ts"
  - "apps/web/src/features/next-soup/soup-view/featured-search-results.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): show list properties on featured channels, chats and folders

[#13114](https://github.com/macro-inc/macro/pull/13114), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

The desktop Search view's Best Matches are local name matches from Quick Access, which carry a name, owner and dates but no list data. Featured documents and tasks were already read back as Soup rows by id (`useFeaturedDocuments`), so they showed the same properties as the rows below them. Channels, chats and folders were not read back. A channel or DM listed by name showed only its name: no latest message and no sender. A folder or chat with a property set showed none.

## Fix

- `featured-documents.ts` becomes `featured-rows.ts`. `useFeaturedRows` takes `{ type, id }` refs and keeps its debounced, cache-first Soup read, one query for all kinds. Each kind is named by its own id: `documentId`, `channelId`, `chatId`, and, for folders, a `projectIdSelf` literal on the folder target. `folderId` would name a folder's subfolders.
- A documents-only read sends the same input as before (the recorded first-page goldens are unchanged).
- `featuredRowReads` splits what is read into two reads. On Search, `listed` holds the local matches less the chats `rankBestMatches` folds, and `unfolded` holds those chats once they are listed. Elsewhere, `listed` holds the documents only. Each read is its own `useFeaturedRows`, so opening `N more chats` changes only the second read's input. A single read would change its input, and until the new answer arrived every featured row would show its bare local data again.
- `soup-view-context.tsx`: the chat fold condition moves into `chatsFolded`, which both the reads and `featuredSearch` use. `withFeaturedDocumentData` is now `withFeaturedRowData`. The mount test now counts three Soup item queries: the list and the two featured reads.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/queries/featured-documents.test.ts`
- `apps/web/src/features/next-soup/queries/featured-rows.test.ts`
- `apps/web/src/features/next-soup/soup-view/featured-search-results.test.ts`
- `apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx`

## Prior art

_not recorded_
