---
pr: 14274
title: "fix(email): focus a restored row after Trash Undo completes"
date: 2026-12-06
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/next-soup/actions/entity-action-context.ts"
  - "apps/web/src/features/next-soup/actions/make-delete-action.ts"
  - "apps/web/src/features/next-soup/actions/make-delete-action.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.test.ts"
  - "apps/web/tests/email-e2e/organise-state.spec.ts"
severity: user-facing
source: written
---

# fix(email): focus a restored row after Trash Undo completes

## Symptom

The Undo notice brings the thread back to Mail, but the keyboard cursor
can stay on the next thread. The next shortcut then acts on that thread.

## Root cause

The cursor moved to the first visible projection of the restored row.
If that row dropped out during the restore, ordinary list focus recovery
moved the cursor to its successor and kept it there.

## Fix

Give the keyboard back to the list at once. Defer moving the cursor
to the restored row until the Undo write completes and the row is listed.
For a queued restore, wait for its replay result before starting the row
lookup. Keep watching for navigation during the restore.
Cancel the cursor handoff if the user leaves the list or changes the
applied search or filters.

## How it was found

Runs 47511219488, 47577864043, and 47586312643 showed the provider
restoring the thread and the cursor remaining on its neighbor. Local
browser traces captured the cursor moving first to the restored row,
then back to the neighbor after the restored row briefly dropped out.

## Prevention

The list action tests exercise the thread appearing and dropping out
during a slow restore and after queue admission. They also cover leaving
the list or changing its search during replay while its neighbor survives.
The mailbox tests check replay success, refusal, and cache retirement
independently of queue admission.
The browser cases confirm that the restored thread takes the next
keyboard action in the original list and that a search started during
the restore keeps its own cursor when the restored result returns.

## Prior art

- [#13077](https://github.com/macro-inc/macro/pull/13077) restored keyboard access to the list after Trash Undo.
- [#13290](https://github.com/macro-inc/macro/pull/13290) held restored rows against stale Mail updates.
- [#13519](https://github.com/macro-inc/macro/pull/13519) let Undo replace an unsent Trash in the durable queue.
