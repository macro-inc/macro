---
pr: 13732
title: "fix(mail): take a trashed mail out of search results at once"
date: 2026-12-04
area: "mail"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/features/next-soup/trash-emails.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/lib/queries/soup/graphql/search-result-deletions.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/index.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.ts"
  - "docs/agent-guide/soup-live-updates.md"
  - "postmortems/2026/2026-12-04-pr13732-take-a-trashed-mail-out-of-search-results-at-once.md"
severity: user-facing
source: written
---

# fix(mail): take a trashed mail out of search results at once

[#13732](https://github.com/macro-inc/macro/pull/13732), merged 2026-12-04.

## Symptom

A mail trashed from Mail's search results could stay listed in them. The row
went away only when the search ran again, or never, while the tab's local cache
was slow. It was seen right after sign-in, when opening the first mail also
took more than 30 s.

## Root cause

Trash took the thread out of Mail's own lists at once but left cached search
results, which live outside the normalized cache, to the server's deletion
push (`dropDeletedSearchResults`). The cache exchange forwards each
subscription result only after its cache effects settle, chained behind every
earlier result for the same subscription. So the push reached the search lists
only once the local cache had processed it. With the tab's cache writes delayed
by 8 s, the deletion frame arrived 1.2 s after Trash, but the row went away
only after 16.8 s.

## Fix

`trashEmails` takes the threads out of every cached search itself, with
`hideSearchEntities`. That helper records where the threads sit, drops them,
and does the same for each search that was still loading when it lands. Its
`restore`, which Undo and a failed Trash already call, puts them back
everywhere it took them from and stops waiting for loading searches. It cancels
no search, unlike Delete on documents, chats and channels, so a search whose
first page is loading is never left pending.

## How it was found

Found during the dev check of #13657 and #13663. It was reproduced on dev with
the soup socket tapped and the tab's cache writes delayed.

## Prevention

A user action that removes something from cached search results now removes it
on the device first, the way it already did for Mail's lists. The server's
push only confirms the change.
