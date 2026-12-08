---
pr: 13690
title: "fix(email): bring a trashed email back once on Undo before the cache holds it"
date: 2026-12-04
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/next-soup/trash-emails.test.ts"
  - "apps/web/src/lib/graphql-cache/session-generation.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.test.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.ts"
  - "apps/web/src/lib/queries/email/trash-undo-queue.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/active-queries.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.ts"
severity: user-facing
source: written
---

# fix(email): bring a trashed email back once on Undo before the cache holds it

[#13690](https://github.com/macro-inc/macro/pull/13690), merged 2026-12-04.

## Symptom

An email trashed while Mail still showed the server's first page, before the
device cache held the thread, came back at Undo and dropped out of the list
again until the restore was answered. The email end-to-end browser suite
failed `organise-state.spec.ts` ("Undo of a Trash the cache could not read
yet brings the thread back once") on `main` for both providers from #13306
on, and "Undo in the Trash notice brings the thread back" failed more often,
with the list's cursor left on another row.

## Root cause

Three causes, each enough to fail the test.

1. #13306 took a Trash's restore fields from the row a Mail list renders
(`shownRecord`), whichever source rendered it. While the list is
network-authoritative that row is the server page's, for a thread the cache
may not hold yet. The thread then counted as predicted, so Undo showed it as
soon as the restore was queued, but that prediction did not keep it in the
cache's lists: once the Trash's answer was written, the cache's record read
`inboxVisible: false` and its evaluation left the thread out until the
restore was answered. #13234 had held exactly these threads hidden until the
answer; #13306 moved them off that path.

2. #13519 shows at Undo every thread of a Trash the cache has not queued yet
(`showEmailUndo`), since the cache's lists still have it. A Trash is not
queued while it reads the threads no list shows from the cache, and a thread
only a server page listed is not in the cache's lists: it showed at Undo and
dropped out once the Trash's prediction was queued.

3. A restore point keeps the cache generation it was read under, and the
restore sends its prediction stamped with it (#13026). In a page that opened
without a stored generation, the restore point can be read before the cache
owner's generation is confirmed (the unknown generation), while the Trash is
queued after it. The cache's queue drops the restore's prediction as stale,
so the Trash's prediction kept the thread out of the cache's lists until the
restore was answered, after Undo had shown it.

## Fix

1. `shownRecord` returns a row only while the list shows the cache's evaluation
(`cachedMail`) and that evaluation keeps no row on a server page's evidence
alone (`cacheMaintained`), and inserts, which are read through the cache. Any
other thread is read from the cache within the 250 ms budget, and without a
prediction keeps its Trash hold until the restore is answered, as #13234
intended.

2. The restore point records which threads a list showed from the cache's
evaluation (`listed`), and `showEmailUndo` shows only those.

3. A restore predicts back only once the page knows the cache owner's
generation (`confirmed` on the session generation), and only from a restore
point read under it (`predictableThreads`); otherwise its threads keep their
Trash hold until the restore is answered, and Undo does not show them early.
Without that wait, a generation confirmed between Undo and the Trash being
queued would leave a thread Undo had shown out of the lists again.

## How it was found

The email end-to-end browser suite on `main`, bisected by run to the merge
of #13306; debug runs logged the cache's record, the list's rows, and each
queued write's generation from Trash to Undo. The third showed once the first two
were fixed, in runs that slowed the Trash's cache read to widen the window
between reading the restore point and queueing the Trash.

## Prevention

`items.test.ts` checks that a row only a server page lists, or a row of a page
the cache keeps partly on server evidence, gives no restore fields, and that a
row the cache's evaluation lists from its own records does.
`mailbox-state.test.ts` checks that Undo keeps hidden a thread only a server
page listed, and that a restore point read under an older generation, or
before the owner's generation is confirmed, predicts nothing back and shows
nothing early. The browser test that caught it covers
the whole path for Gmail and Outlook.

## Prior art

- [#13306](https://github.com/macro-inc/macro/pull/13306): introduced the first cause; took restore fields from any rendered row so Undo would not wait on a busy cache.
- [#13234](https://github.com/macro-inc/macro/pull/13234): holds a thread with no prediction until its restore is answered; the path this fix returns uncached threads to.
- [#13519](https://github.com/macro-inc/macro/pull/13519): introduced the second cause; shows an unqueued Trash's threads at Undo.
- [#13026](https://github.com/macro-inc/macro/pull/13026): made the restore point keep its generation and stamp the prediction with it; an earlier fix of a restored email dropping out of the list after Undo.
- [#13074](https://github.com/macro-inc/macro/pull/13074): an earlier fix of the same symptom.
- [#13682](https://github.com/macro-inc/macro/pull/13682): keeps a thread an Undo brings back to the inbox reading as not done while its Trash's late prediction lands. That covers a row still in the cache's lists, not one the cache's lists leave out; with it on `main` and without this fix, the Undo test still failed 26 of 30 runs. This fix keeps its inbox projection on every restore hold and decides only which threads Undo shows at once and predicts back.
