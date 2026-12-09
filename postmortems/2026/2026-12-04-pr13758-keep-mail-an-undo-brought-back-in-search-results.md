---
pr: 13758
title: "fix(search): keep mail an Undo brought back in search results"
date: 2026-12-04
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/queries/email/trash-visibility.ts"
  - "apps/web/src/lib/queries/soup/graphql/search-result-deletions.ts"
  - "apps/web/src/lib/service-clients/service-storage/email-restore-deletions.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/email-restore-deletions.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts"
  - "docs/agent-guide/soup-live-updates.md"
  - "postmortems/2026/2026-12-04-pr13758-keep-mail-an-undo-brought-back-in-search-results.md"
severity: user-facing
source: written
---

# fix(search): keep mail an Undo brought back in search results

[#13758](https://github.com/macro-inc/macro/pull/13758).

## Symptom

A mail could be trashed from Mail's search and brought back with Undo, then
disappear from the search results again a few seconds later, though it was
back in the mailbox. It stayed out until the search reloaded. This happened
when the tab's local cache was slow to process updates.

## Root cause

#13732 made Trash take threads out of cached searches at once and Undo put them
back. The server's realtime deletion still drops the same threads from cached
searches (`dropDeletedSearchResults`), but only once the local cache has
processed it. The restore deletion exchange holds back a deletion that arrives
while a restore holds the thread. A deletion that reached the socket before
the Undo had already passed that exchange and was waiting in the cache's
queue. With the tab's cache writes delayed by 8 s, it reached the searches
7.9 s after the Undo and removed the restored rows. A restore pushes nothing
that cached searches keep, so nothing brought them back.

Desktop Search and phone Search kept the mail in the first dev runs only
because the deletion reached the socket after the Undo there, so the exchange
caught it. Preview runs where it came first showed the same loss on both.

## Fix

The search drop leaves a thread alone while a restore that began after the
deletion passed the restore deletion exchange holds the thread. A deletion that
the exchange passed on after reading the thread again from the primary is
stamped then, so it still drops the thread unless a later restore brought it
back (`emailDeletionPredatesRestore`). Each restore registers with the exchange
which threads it holds, from the same holds Mail's lists respect.

## How it was found

It came up during the dev check of #13732, while Undo was tested with the
tab's cache writes delayed and the soup socket tapped.

## Prevention

The websocket tests in `graphql-soup-websocket.test.ts` pin both orders: a
Trash deletion that lands after the restore began leaves the search row alone,
and a deletion confirmed during the restore drops it unless a later restore
began first.

## Prior art

- [#13290](https://github.com/macro-inc/macro/pull/13290)
  `postmortems/2026/2026-12-03-pr13290-keep-a-thread-brought-back-with-undo-in-mail-lists.md`:
  restore holds and the deletion recheck kept Mail's lists safe from a late
  Trash deletion, but cached searches never consulted them.
- [#13663](https://github.com/macro-inc/macro/pull/13663)
  `postmortems/2026/2026-12-04-pr13663-bring-a-mail-back-into-search-results-after-undo.md`:
  a restore pushes nothing cached searches keep, so whatever drops a restored
  row from them leaves it out until the search reloads.
- [#12526](https://github.com/macro-inc/macro/pull/12526)
  `postmortems/2026/2026-12-01-pr12526-drop-items-deleted-elsewhere-from-cached-search.md`:
  added the realtime deletion drop for cached searches, the consumer that
  lacked the hold.
- [#13682](https://github.com/macro-inc/macro/pull/13682)
  `postmortems/2026/2026-12-04-pr13682-stop-a-thread-brought-back-with-undo-from-vanishing.md`:
  the restore hold covered list membership but not a late field change.

Pattern: each reader of the Trash's late deletion or prediction has had to
learn about restore holds separately.
