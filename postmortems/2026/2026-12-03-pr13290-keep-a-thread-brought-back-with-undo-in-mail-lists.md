---
pr: 13290
title: "fix(email): keep a thread brought back with Undo in Mail lists"
date: 2026-12-03
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/queries/email/mailbox-state.test.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.ts"
  - "apps/web/src/lib/queries/email/trash-visibility.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-soup-live-query.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/email-restore-deletions.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/email-restore-deletions.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
severity: user-facing
source: backfilled
---

# fix(email): keep a thread brought back with Undo in Mail lists

[#13290](https://github.com/macro-inc/macro/pull/13290), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

After Undo of a Trash, a Mail list could show the thread, drop it for about a second, then show it again. It happened during the first catch-up after opening Mail and also after it, on Gmail and Outlook. Three sources that are older than the restore can each leave the thread out after the restore's prediction has put it back:

1. A server page read after the Trash committed and before the restore was sent. Mail lists have no live predicate query: `displayLocalProjection()` drops the local projection when the new server page lacks one of its baseline keys, and `networkIsAuthoritative()` then shows the raw page until the next local evaluation lands.
2. The Trash's realtime `GraphqlCacheDeletion` (the realtime consumer turns a thread's Trash into a Soup deletion). It arrives 0.7–1.2 s after the Trash commit, often after the restore's commit, and the engine's key delete leaves no tombstone, so it removes the record the restore had just written.
3. A cache evaluation that leaves the thread out and lands after the restore. In the traces, this was always an evaluation run between the stale deletion (source 2) and the restore's realtime update, delayed behind a slow Mail page write in the cache queue.

## Fix

- **Restore hold** (`holdEmailRestore`, `restoredEmailKeys` in `queries/email/trash-visibility.ts`, next to the Trash hold). Undo and Restore hold their threads while the restore is pending and for the Trash hold's 30 seconds after it is answered. A failed or refused restore, a queue reset before the answer, and a newer Trash end the hold at once. So do 30 seconds without an answer, as for the Trash holds Undo releases, since an answer can be lost when the cache host retires. A replayed restore narrows the hold to the threads its acknowledgement accepted. The hold never shows a row by itself.
- **List rule** (`create-soup-live-query.ts`, cached Mail views only). While a thread is held, a server page that omits it does not take the list away from a local evaluation that shows it: `displayLocalProjection()` keeps the local projection and `networkIsAuthoritative()` stays on it (covers source 1). The reverse is deliberately not done. A server page that lists a held thread can be older than the Trash, for example an Inbox page loaded before the Trash, which a restore doesn't re-read. Switching the whole list to that page would bring back rows archived since and lose newer mail.

  With no restore hold, both functions take exactly the old paths. A test checks that lists with no held thread, or with a hold on a thread they don't show, render the same sequence as before. Another test opens a list while a hold is already active, which is what happens when Mail mounts after an Undo from an open email.
- **Deletion guard** (`service-storage/email-restore-deletions.ts`, placed after the normalized cache exchange). The list rule cannot cover source 2 when no server page shows the thread, and source 3 follows from source 2, so this is still needed. A held thread's realtime deletion is taken out of the subscription frame before the cache sees it. The frame's other patches, and its error or end, still go through. Once the restore is answered (or refused, or the hold ends), the thread is read again from the primary (`RecoverEmailThreadFolderRow`, network-only), and Mail membership is read from the cache once that answer is written. The deletion is passed on only if the read finds the thread gone or out of Mail, which means it was trashed again elsewhere or the restore was refused, and no later restore of the thread still holds it. A later restore that does takes the deletion over and rechecks once it is answered, so a read made before it never removes the thread it predicted back. It goes back into the same pipeline under the socket frame's own session stamp, so the cache, search results and Mail attachment lists handle it as they would have. A failed read, or a session change, drops it. Each recheck is an `email.trash.deletion_recheck` span with the thread id and an `email.deletion_recheck.outcome` of `kept`, `deleted`, `deferred` (handed to a later restore) or `unread`. A failed or timed-out read marks the span failed. The registry lives in service-storage and

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/13290)._

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/email/mailbox-state.test.ts`
- `apps/web/src/lib/queries/soup/graphql/items.test.ts`
- `apps/web/src/lib/service-clients/service-storage/email-restore-deletions.test.ts`

## Prior art

_not recorded_
