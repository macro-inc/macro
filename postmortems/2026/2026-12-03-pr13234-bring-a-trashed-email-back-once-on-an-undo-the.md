---
pr: 13234
title: "fix(email): bring a trashed email back once on an Undo the cache could not predict"
date: 2026-12-03
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.test.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.ts"
  - "apps/web/src/lib/queries/email/trash-visibility.ts"
  - "apps/web/tests/email-e2e/organise-state.spec.ts"
severity: user-facing
source: backfilled
---

# fix(email): bring a trashed email back once on an Undo the cache could not predict

[#13234](https://github.com/macro-inc/macro/pull/13234), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Undo of an email Trash could show the email again and then take it away for a moment. The Trash reads each thread's fields from the cache before it is sent (250 ms at most) so the Undo can predict the thread back. Right after opening Mail the cache has not stored the list's page yet, and on a busy cache the read misses its budget; the Undo then went out with no prediction while the Trash's own prediction (out of the inbox, previews cleared) stayed queued. Undo released the Trash hold, so the list showed the email from its older page, dropped it once it read the cache, and showed it again only when the restore was answered.

**Approach** (Mail only, `queries/email/mailbox-state.ts` and `trash-visibility.ts`)
- An Undo that has no restore point for a thread keeps that thread's Trash hold until its restore is answered, refused or its queue resets, and never longer than a Trash hold's 30 seconds, so a restore waiting offline cannot keep it hidden. Threads it can predict show again at once, as before.
- The delayed release lets the thread go only from the holds that hid it at Undo, so a newer Trash of the same thread keeps hiding it. Each batch of a large Undo releases its own threads when its own restore is answered.

**Behavior changes**
- Right after opening Mail (or when the read missed its budget), Undo brings the email back once, when the restore is answered (about 0.3 to 0.6 s locally), instead of showing it and dropping it again.
- A refused restore still releases the hold, leaves the thread in Trash and shows "Failed to restore from Trash".

**Tradeoffs**
- A thread with no prediction now waits for the restore's answer even where the list could have shown it from its page; showing it there is what made it drop out again when the list switched to the cache.
- With no cache host at all, every thread has no prediction, so each waits for its restore's answer.

**Left out on purpose**
- Using a restore-point read that answers after its 250 ms: the cache worker runs queued writes ahead of reads, so a late answer usually already shows the Trash's own prediction, and the read's `identity.pending` does not say so (it only tracks writes that create entities).
- Taking the restore point from the list's rows: the list's page does not fetch the preview references Inbox membership needs (they are cache-only fields).
- Any change to the shared cache: it already keeps a newer pending write above an older one; here the newer write had nothing to predict.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/email/mailbox-state.test.ts`
- `apps/web/tests/email-e2e/organise-state.spec.ts`

## Prior art

_not recorded_
