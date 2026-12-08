---
pr: 13519
title: "fix(email): let Undo cancel an unsent Trash and survive a closed tab"
date: 2026-12-04
area: "email"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/next-soup/trash-emails.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.ts"
  - "apps/web/src/lib/graphql-cache/exchange/optimistic.ts"
  - "apps/web/src/lib/queries/email/folders.test.ts"
  - "apps/web/src/lib/queries/email/list-revalidations.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.test.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.ts"
  - "apps/web/src/lib/queries/email/outbox-session.test.ts"
  - "apps/web/src/lib/queries/email/outbox-session.ts"
  - "apps/web/src/lib/queries/email/read-state-graphql.test.tsx"
  - "apps/web/src/lib/queries/email/read-state.ts"
  - "apps/web/src/lib/queries/email/trash-undo-queue.test.ts"
  - "apps/web/src/lib/queries/email/trash-visibility.ts"
  - "apps/web/src/lib/queries/email/undo-intents.ts"
  - "apps/web/src/lib/queries/soup/graphql/active-queries.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-soup-live-query.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/email-mailbox-effects-exchange.ts"
  - "apps/web/src/lib/service-clients/service-storage/email-restore-deletions.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/email-restore-deletions.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: written
---

# fix(email): let Undo cancel an unsent Trash and survive a closed tab

[#13519](https://github.com/macro-inc/macro/pull/13519), merged 2026-12-04.

## Symptom

On phones, Undo after a Trash in Mail could take up to 15 seconds to bring the threads back, a restored row could leave the list for a moment, and an Undo was lost if Mail closed before its restore went out.

## Root cause

Four separate faults. After every folder or read-state write, Mail re-read every mounted list the cache cannot keep current, including lists that never hold a thread (project recents, a 500-row page), and each re-read rewrote that page in the cache worker for 1.8 to 4.9 s, so the restore's enqueue waited behind them. The restore only queued behind the Trash, so a Trash not yet sent still reached the server and realtime deleted the thread. A list guard gave way when a stale server page also left out another thread. The Trash's realtime update could arrive after the restore's answer and write the thread out of the Inbox again. Undo kept nothing on the device, so a closed tab lost it.

## Fix

Re-reads skip lists whose filters rule out email threads. Undo sends each restore under the uuid of the Trash batch it undoes, so the cache's durable queue replaces a Trash it has not sent; writes are matched by uuid plus the queue's transaction id. Undo intents persist in user-scoped storage and replay at outbox start, never past a Trash still held in a paused queue. The stale-page guard holds while a restore holds a thread, and realtime updates that have a held thread out of the Inbox are kept off the socket until the restore is answered.

## How it was found

Timed Undo runs on dev phones, with cache-worker and queue captures showing where the 15 seconds went; code reading for the closed-tab case.

## Prevention

`trash-undo-queue.test.ts` covers an unsent Trash replaced by its restore, the closed-tab replay, a paused queue and a refused restore; `folders.test.ts` and `read-state-graphql.test.tsx` count the lists re-read after a write; `items.test.ts` and `email-restore-deletions.test.ts` cover the stale page and the late realtime update.

## Prior art

- [#13331](https://github.com/macro-inc/macro/pull/13331): the Trash's settlement re-reads ran ahead of the restore while it queued behind a busy cache; this PR narrows those re-reads to lists that can hold email.
- [#13290](https://github.com/macro-inc/macro/pull/13290): a stale page or the Trash's late realtime deletion dropped the restored thread; the hold here also covers a page that leaves out another thread and a late realtime update.
- [#13453](https://github.com/macro-inc/macro/pull/13453): writes enter the durable queue before anything that can wait, batches back to back; Undo's restores keep that order.
- [#13306](https://github.com/macro-inc/macro/pull/13306) (`postmortems/2026/2026-12-03-pr13306-bring-a-trashed-email-back-at-once-on-undo-while.md`): keep cache reads off the restore path.
- [#13234](https://github.com/macro-inc/macro/pull/13234): an Undo with no restore point keeps the Trash hold until its restore is answered, as a replayed Undo does here.
- [#12922](https://github.com/macro-inc/macro/pull/12922): trash holds outlast stale and replica-lagged page reads.

Pattern: most earlier fixes held the restored thread against an older page, deletion or cache write landing after the restore; the rest moved cache work out of the write's path. This PR adds the case where the Trash itself had not been sent.
