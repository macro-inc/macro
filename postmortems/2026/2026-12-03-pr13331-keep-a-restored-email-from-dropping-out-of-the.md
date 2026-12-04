---
pr: 13331
title: "fix(email): keep a restored email from dropping out of the list again"
date: 2026-12-03
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.test.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.ts"
  - "apps/web/src/lib/queries/email/trash-visibility.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/email-restore-deletions.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/email-restore-deletions.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
severity: user-facing
source: backfilled
---

# fix(email): keep a restored email from dropping out of the list again

[#13331](https://github.com/macro-inc/macro/pull/13331), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

After #13290 and #13306, Undo of an email Trash still made the row flicker in 29 of 50 dev runs: the email came back, left the list again, then returned. Three causes showed in the wire captures and the page's spans:

- **Short drops (20-550 ms), desktop and phone.** Undo released the Trash's hold on each thread it predicts back before the restore was sent. A list that had not yet evaluated the Trash's own prediction showed the row from its pre-Trash data; the Trash's evaluation then hid it, and the restore's evaluation brought it back.
- **Long drops (seconds), phone, from an open email.** When the Trash committed, the cache re-read the Mail lists it cannot keep current (the Trash's settlement revalidations). That read ran before the restore was sent, so the page left the thread out and the row disappeared until a page read after the restore. The restore was still waiting in the mutation queue behind the Trash, whose attempt includes writing its answer into a busy cache.
- **A restored thread's deletion forwarded.** Twice, on the phone, the deletion recheck forwarded the Trash's realtime deletion of a thread the restore had brought back. The recheck's own read from the primary said the thread was in Inbox, but the recheck decided from a cache read made after that answer was written. In the backed-up cache, a later write of the Trash had landed in between.

## Fix

- **Holds released at enqueue** (`queries/email/mailbox-state.ts`). Undo and Restore keep the Trash hiding each thread they predict back until the last restore batch's prediction is in the cache's queue (`onEnqueued`, now passed with the predicted restore's context too), instead of releasing it before the restore is sent. A restore the cache never queues releases them once it is sent or answered. The holds are taken at the start (`emailTrashHoldsOf`), so a newer Trash of a thread made in between keeps hiding it. `releaseEmailTrashHolds` had no other caller and is removed; tests use `emailTrashHoldsOf`.
- **The Trash's re-read handed to the restore** (`service-storage/email-restore-deletions.ts`, `graphql-soup.ts`, `graphql-cache/exchange/normalized-cache-exchange.ts`). An Undo looks up the Trashes hiding its threads once, before its first batch (`emailTrashUuidsOf`), and each restore batch registers them until it is answered, fails, the queue resets, or a Trash hold's time passes. While a Trash is registered, its post-commit Mail list reads are delegated (`emailTrashRereadLeftToRestore`), and the restore reads the same lists once it is answered. A restore the cache never queues (sent straight on, or not admitted) does not read the lists after it, so if a Trash skipped its re-read for it, it reads the active lists the cache cannot keep current itself. The cache exchange's `delegateRevalidation` hook now also receives the write that committed, so an owner can take over the reads of particular writes; the channel delegate ignores it.
- **The recheck decides from its own answer** (`email-restore-deletions.ts`). Kept when the primary's answer shows the thread in Mail (the inbox flag or a Mail preview); otherwise the deletion goes on after the answer is written, as before. A failed read still drops the deletion. The exchange no longer reads the cache, so it no longer takes the cache host.
- `apps/web/AGENTS.md` describes all three.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts`
- `apps/web/src/lib/queries/email/mailbox-state.test.ts`
- `apps/web/src/lib/queries/soup/graphql/items.test.ts`
- `apps/web/src/lib/service-clients/service-storage/email-restore-deletions.test.ts`

## Prior art

_not recorded_
