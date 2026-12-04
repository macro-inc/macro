---
pr: 13026
title: "fix(email): bring a trashed email back at once on Undo"
date: 2026-12-02
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-email/component/useEmailThreadTools.tsx"
  - "apps/web/src/features/next-soup/actions/make-delete-action.ts"
  - "apps/web/src/features/next-soup/trash-emails.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.test.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.ts"
  - "apps/web/src/lib/service-clients/service-storage/email-mailbox-effects-exchange.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/email-mailbox-state.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/tests/email-e2e/organise-state.spec.ts"
severity: user-facing
source: backfilled
---

# fix(email): bring a trashed email back at once on Undo

[#13026](https://github.com/macro-inc/macro/pull/13026), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **Restore point.** Before a Trash batch is sent, `setEmailMailboxFolderStates` reads from the cache the thread fields that a Trash's answer replaces (the new `EmailTrashRestoreFields` fragment), with the authorization epoch they were read under, into an object the caller owns. The existing trash hold hides the rows first, so the read never delays the row leaving the list. The read gives up after 250 ms, so the Trash is never held back from the durable queue for long.
- **Undo predicts the thread back.** The restore is sent with those fields as its optimistic answer (`optimisticMutationContext`, stamped with the snapshot's epoch), the way Mail's other actions predict their result. A thread the cache did not hold keeps the plain prediction and comes back when the restore is answered, as before.
- **The restore queues behind the Trash instead of waiting for its answer.** Undo waits only until the last Trash batch is in the cache's durable queue (its `onEnqueued`, while the host the client was made with is still enabled), which runs writes in order. A Trash the cache sends straight to the network (disabled or retired cache, lost owner lock, rejected enqueue) never counts, and Undo then waits for its answer as before, skipping the restore if the Trash failed. Undo also waits for that answer when the cache has paused or retired since the Trash went in, since the restore would then go straight out ahead of it. When a Trash fails in part after Undo already sent the restore, it no longer reverts those threads a second time.
- **Refusals.** A restore answered live reports a refusal as before. A restore queued behind the Trash is reported done once admitted, as every queued Mail write is (offline Undo relies on it). It then watches its settlement and the per-thread answer, which the mailbox effects exchange now publishes for restores as it does for Trashes. If the server refuses it, the prediction drops, the row leaves, and "Failed to restore from Trash" shows. Both notice callers go through `undoTrashWithNotice`, which reports once: a refusal before Undo resolves replaces "Restored from Trash", and one after it follows it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/trash-emails.test.ts`
- `apps/web/src/lib/queries/email/mailbox-state.test.ts`
- `apps/web/tests/email-e2e/organise-state.spec.ts`

## Prior art

_not recorded_
