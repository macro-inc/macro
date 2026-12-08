---
pr: 13694
title: "fix(search): show a mail's current read state in search results"
date: 2026-12-04
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/search-read-state.test.ts"
  - "apps/web/src/lib/queries/soup/search-read-state.ts"
  - "apps/web/src/lib/queries/soup/search.test.tsx"
  - "apps/web/src/lib/queries/soup/search.ts"
  - "docs/agent-guide/soup-live-updates.md"
  - "postmortems/2026/2026-12-04-pr13694-show-a-mails-current-read-state-in-search-results.md"
severity: user-facing
source: written
---

# fix(search): show a mail's current read state in search results

[#13694](https://github.com/macro-inc/macro/pull/13694), merged 2026-12-04.

## Symptom

A mail opened from Search's results still showed as unread in them when you
went back, and one marked unread from the mail still showed as read, until the
search ran again. Search on a computer and a phone did it, and so did Mail's
own search.

## Root cause

Search results come from the search service and are cached per query outside
the normalized cache. Each email row took its read state from the response
(`is_read`) once. Opening a thread or Mark unread writes `isRead` to the
normalized cache, which Mail's own lists read, but nothing carried it to the
cached search results. Bringing it over outright would not do either: the
search service writes nothing to the cache, so a cached record older than a
search's answer would override the answer, and searching again could not
correct it.

## Fix

Each search page records the cache's read state of its threads as it arrives
(`readStatesAtFetch`), waiting on the cache for at most 200 ms.
`followSearchReadStates` reads the threads a search
lists again on each change to the cache's `email` bucket, and the query's
`select` shows the cache's state for a thread whose state changed since its
page arrived. Once that happens, `forgetMovedReadStates` drops the page's
record of the thread, keeping the query's update time, so the cache's state
stays the row's even when it returns to the recorded one. The hook reads its
data through `queryReadyGate` and follows the cache host reactively, clearing
the overlay when the cache goes away.

## How it was found

Found while verifying #13657 and #13663 on their previews.

## Prevention

`search-read-state.test.ts` covers showing a changed state and keeping an
unchanged one, recording a page's states, following an open and a Mark
unread, out-of-order reads, a slow cache not holding a search, keeping the
states through a failed read, letting go of the cache, and the reads at 300
and 600 listed threads. On a real query client it covers dropping a moved
record without changing the search's update time, leaving an invalidated or
failed search alone, and dropping the record again from a page that lands after. `search.test.tsx` checks the hook does not suspend the view
that shows it. Each fails without its part of the change. The `select` wiring
itself is covered by the preview and dev checks.

## Prior art

- `readSoupPage` lays the cache's mail flags over Mail's list snapshots, which
  come from GraphQL responses that also write the cache.
- `dropDeletedSearchResults` and `searchEntityRestorePoint` carry deletions and
  Undo into the same cached search results.
