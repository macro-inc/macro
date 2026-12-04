---
pr: 0
title: "fix(email): bring a trashed email back once on Undo before the cache holds it"
date: 2026-12-04
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/queries/email/mailbox-state.ts"
  - "apps/web/src/lib/queries/soup/graphql/active-queries.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.ts"
severity: user-facing
source: written
---

# fix(email): bring a trashed email back once on Undo before the cache holds it

[#0](https://github.com/macro-inc/macro/pull/0), merged YYYY-MM-DD.

## Symptom

An email trashed while Mail still showed the server's first page, before the
device cache held the thread, came back at Undo and dropped out of the list
again until the restore was answered. The email end-to-end browser suite
failed `organise-state.spec.ts` ("Undo of a Trash the cache could not read
yet brings the thread back once") on `main` for both providers from #13306
on, and "Undo in the Trash notice brings the thread back" failed more often,
with the list's cursor left on another row.

## Root cause

#13306 took a Trash's restore fields from the row a Mail list renders
(`shownRecord`), whichever source rendered it. While the list is
network-authoritative that row is the server page's, for a thread the cache
may not hold yet. The thread then counted as predicted, so Undo showed it as
soon as the restore was queued, but that prediction did not keep it in the
cache's lists: once the Trash's answer was written, the cache's record read
`inboxVisible: false` and its evaluation left the thread out until the
restore was answered. #13234 had held exactly these threads hidden until the
answer; #13306 moved them off that path.

## Fix

`shownRecord` returns a row only while the list shows the cache's evaluation
(`cachedMail`) and that evaluation keeps no row on a server page's evidence
alone (`cacheMaintained`), and inserts, which are read through the cache. Any
other thread is read from the cache within the 250 ms budget, and without a
prediction keeps its Trash hold until the restore is answered, as #13234
intended.

## How it was found

The email end-to-end browser suite on `main`, bisected by run to the merge
of #13306; a debug run logged the cache's record and the list's rows from
Trash to Undo.

## Prevention

`items.test.ts` checks that a row only a server page lists, or a row of a page
the cache keeps partly on server evidence, gives no restore fields, and that a
row the cache's evaluation lists from its own records does. The browser test
that caught it covers the whole path for Gmail and Outlook.

## Prior art

- [#13306](https://github.com/macro-inc/macro/pull/13306): introduced this; took restore fields from any rendered row so Undo would not wait on a busy cache.
- [#13234](https://github.com/macro-inc/macro/pull/13234): holds a thread with no prediction until its restore is answered; the path this fix returns uncached threads to.
- [#13519](https://github.com/macro-inc/macro/pull/13519): lets Undo replace an unsent Trash; did not change which rows give restore fields.
- [#13074](https://github.com/macro-inc/macro/pull/13074) and [#13026](https://github.com/macro-inc/macro/pull/13026): earlier fixes of a restored email dropping out of the list after Undo.
