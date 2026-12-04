---
pr: 13663
title: "fix(mail): bring a mail back into search results after Undo"
date: 2026-12-04
area: "mail"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/features/next-soup/trash-emails.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/index.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.ts"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/soup-live-updates.md"
  - "postmortems/2026/2026-12-04-pr13663-bring-a-mail-back-into-search-results-after-undo.md"
severity: user-facing
source: written
---

# fix(mail): bring a mail back into search results after Undo

[#13663](https://github.com/macro-inc/macro/pull/13663), merged 2026-12-04.

## Symptom

In Mail, a mail opened from a search and moved to Trash, then restored with
Undo, stayed missing from the search results until the search ran again. Search
on a phone did the same.

## Root cause

Search results are cached per query outside the normalized cache. When the
server pushes the Trash's `GraphqlCacheDeletion`, `dropDeletedSearchResults`
drops the thread from every cached search, but the restore pushes only an
upsert, which those caches ignore. `trashEmails` rolled back only the email
queries. Mail's search turns local name matching off, and Search on a phone listed
only those results too, so neither showed the mail again; Search on a computer
found it by name from the normalized cache, which follows Undo.

## Fix

`searchEntityRestorePoint` records where the threads sit in each cached search
when `trashEmails` starts, and its `restore` puts back each one a search has
lost, at its page and position. Undo calls it beside its email rollback and
again once the restore it sends is answered, in case the deletion arrived
after. A failed or refused restore reads those searches again, and a Trash
that fails puts its threads back.

## How it was found

Found while verifying #13596 on its preview.

## Prevention

`operations.test.ts` covers putting dropped results back in place across
pages and leaving searches that still list them alone. `trash-emails.test.ts`
checks Undo restores them at Undo and once answered, and that a failed or
refused restore reads them again; those fail without the change. An Undo left
to the replay while the cache is paused gets only the first restore.

## Prior art

- `dropDeletedSearchResults` added dropping deleted items from cached
  searches; this is the restore side for email Trash.
- `removeSearchEntities` rolls back its own removal from cached searches with a
  snapshot of the whole results.
