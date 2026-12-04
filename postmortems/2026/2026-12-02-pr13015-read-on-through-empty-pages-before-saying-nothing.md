---
pr: 13015
title: "fix(search): read on through empty pages before saying nothing was found"
date: 2026-12-02
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/soup-view/search-further.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/search-further.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/lib/i18n/locales/en/search-results.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): read on through empty pages before saying nothing was found

[#13015](https://github.com/macro-inc/macro/pull/13015), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

A Search page can come back with no rows but with a next cursor. The service checked a page of candidates and kept none of them, which happens with `has:attachment` alone when recent mail has no attachment.

The desktop Search view read its next page only when the list scrolled near its end. A first page without rows showed the empty state, so it said "No results for "has:attachment"" though later pages held matches. Mail and phone Search read on through such pages and list them.

## Fix

- `soup-view-context.tsx` runs Mail's `advanceEmptyPages` (`email-view/queries`) over whichever source the Search view lists from:
  - the service search, for a search with words or with operators the service reads (`has:attachment`);
  - the items feed, for operators the feed lists alone (`type:doc`).

  Its rows are the server's own rows, so rows the client filters drop never start a read. It is keyed by the request: the text sent, the bound tokens and the list's filters. Spacing alone starts no new read.
- The source's `fetchNextPage` goes through the read-on in the Search view, so scroll-end and hotkey loads read on too. It gains two optional accessors:
  - `stoppedShort`, for the Search further row;
  - `readingOn`, which keeps the view's load trace (`list.search.pages`) pending until the read-on settles.
- `soup-view.tsx` renders `SearchFurther` (a new component, in Mail's load-more button style) in place of the empty state or after the last row.
  - It checks after layout whether the list is too short to scroll, using the scroller's own size, and checks again when that size is first measured.
  - The check runs on a timer, so a hidden tab is not skipped.
- A page that fails on the way counts only when the next-page read failed (`isFetchNextPageError`), not when a refetch of loaded pages failed.
- Only the Search view changes. Other soup views keep their paging exactly as before.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/search-further.test.tsx`
- `apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx`

## Prior art

_not recorded_
