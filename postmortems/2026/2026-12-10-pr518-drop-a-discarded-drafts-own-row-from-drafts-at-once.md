---
pr: 518
title: "fix(email): drop a discarded draft's own row from Drafts at once"
date: 2026-12-10
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/core/local-draft.ts"
  - "apps/web/src/features/email-thread/queries/thread-source.ts"
  - "apps/web/src/lib/queries/email/draft-sync.scenarios.test.ts"
  - "apps/web/src/lib/queries/email/local-draft-entities.ts"
  - "apps/web/src/lib/queries/email/local-draft-source.test.ts"
  - "apps/web/src/lib/queries/email/local-drafts.ts"
  - "apps/web/src/lib/queries/email/thread-drafts.test.ts"
  - "apps/web/src/lib/queries/email/thread-drafts.ts"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
  - "postmortems/2026/2026-12-10-pr518-drop-a-discarded-drafts-own-row-from-drafts-at-once.md"
severity: user-facing
source: written
---

# fix(email): drop a discarded draft's own row from Drafts at once

[#518](https://github.com/macro-inc/macro-internal/pull/518).

## Symptom

Discarding a new email while its first save was still on its way left its "Saved on this device" row in Drafts. The row stayed until the save came back. After a reload interrupted the discard, it stayed until a page start managed to queue the delete.

## Root cause

A discard is recorded beside the working copy first (`deleteAttemptId`). The copy becomes `deleting` only when the mutation queue admits the delete, and the composer waits for the in-flight save before queueing it. `isListedLocalDraft` hid only `synced` and `deleting` copies, so a copy whose discard was requested but not yet admitted kept its row. #10253 introduced that requested state. #509 taught the thread view to treat it as gone, but the list kept its own predicate.

## Fix

`isListedLocalDraft` hides a copy whose discard is pending, requested or admitted, through the same `draftDiscardPending` check the thread view uses. A refused discard (`delete-failed`) clears the request, so that copy keeps its row with Retry discard. The list's Discard draft keeps the old predicate (`isDiscardableLocalDraft`). It still queues a requested copy's delete, which coalesces with the pending one, so a thread it can't read doesn't fail that discard.

The server draft that the in-flight save made keeps its own row in its server thread until the delete answers. The copy never learns that draft's or thread's ID, and the server resolves client handles only on draft saves and deletes. That part is left for a server change.

## How it was found

Found while fixing #509. Reproduced in the draft-sync scenario harness: the copy stays `queued` with its discard requested for the whole save, and again after a reload whose next tab's enqueue is refused. An independent review of the first version found that it also changed the list's Discard draft. It also found that the agent-guide wording promised more than the change does.

## Prevention

`draft-sync.scenarios.test.ts` samples the list's local rows while the save is on the wire and after a reload that could not queue the delete. Each sample fails on its own without the fix. `local-draft-source.test.ts` keeps a refused discard's row, and `thread-drafts.test.ts` keeps a requested copy in the list's Discard draft when the thread read fails.

## Prior art

- [#509](https://github.com/macro-inc/macro-internal/pull/509) (`postmortems/2026/2026-12-10-pr509-keep-a-draft-deleted-mid-save-from-reopening.md`): the same requested-but-not-admitted state, fixed in the thread view only. This PR moves its check beside the list predicate so both read it.
- [#10253](https://github.com/macro-inc/macro/pull/10253) (`postmortems/2026/2026-11-10-pr10253-stop-false-draft-sync-failures-and-failed-follow.md`): introduced the requested state and its window. Every surface that filters working copies has to decide what it does with it.
- [#11316](https://github.com/macro-inc/macro/pull/11316) (`postmortems/2026/2026-11-18-pr11316-drop-a-discarded-draft-from-its-list-as-the.md`): a list removal keyed by the wrong draft ID. The server row left out here has the same mismatch: the copy has no server ID to remove it by.
