---
pr: 13758
title: "fix(search): keep mail an Undo brought back in search results"
date: 2026-12-04
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/graphql/search-result-deletions.ts"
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

The search drop leaves a thread alone while a restore holds it
(`restoredEmailKeys`), the same hold Mail's lists already use. A deletion that
the exchange passed on after reading the thread again from the primary
(`emailDeletionConfirmedAfterRestore`) still drops it.

## How it was found

It came up during the dev check of #13732, while Undo was tested with the
tab's cache writes delayed and the soup socket tapped.

## Prevention

Anything that drops rows from cached search results because of a server push
now respects the restore hold that Mail's lists respect. A new consumer of the
deletion push should check the same holds.
