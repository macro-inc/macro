---
pr: 14266
title: "fix(email): report a refused archive Undo after replay"
date: 2026-12-06
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/email/integration.ts"
  - "apps/web/src/lib/queries/email/observe-mutation-settlement.ts"
  - "apps/web/src/lib/queries/email/read-state.ts"
  - "apps/web/src/lib/queries/email/thread.ts"
  - "apps/web/src/lib/queries/undo.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-email-archive-state.ts"
  - "apps/web/tests/email-e2e/states-thread-toasts.spec.ts"
severity: user-facing
source: written
---

# fix(email): report a refused archive Undo after replay

## Symptom

Undo in a thread's Marked as not done notice could fail without showing a failure notice.

## Root cause

The Undo handler accepted admission to the durable queue as completion. If replay later refused the write and rolled back the optimistic archive, the notice handler had already returned.

## Fix

Give archive Undo and Redo a mutation UUID and observe settlement before
submitting. Propagate a permanent refusal through the existing notice
handler. Stop observing when the queue is reset, the host retires, or the
account changes.

## How it was found

Browser runs 47506011956 and 47595618296 show the service refusing the archive write and the queue rolling it back while no failure notice appears.

## Prevention

The thread notice browser test covers an immediate refusal and a temporary
outage followed by a permanent refusal on replay. Both must show the
failure notice.

## Prior art

- [#11346](https://github.com/macro-inc/macro/pull/11346) made Mark unread follow a queued write to settlement.
- [#13702](https://github.com/macro-inc/macro/pull/13702) corrected the state a refused archive Undo leaves in Gmail.
