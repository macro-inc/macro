---
pr: 11316
title: "fix(email): drop a discarded draft from its list as the discard starts"
date: 2026-11-18
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/email/draft-queue.test.ts"
  - "apps/web/src/lib/queries/email/draft-queue.ts"
  - "apps/web/src/lib/queries/email/graphql/draft.test.ts"
  - "apps/web/src/lib/queries/email/graphql/draft.ts"
  - "apps/web/src/lib/queries/email/graphql/optimistic-thread.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): drop a discarded draft from its list as the discard starts

[#11316](https://github.com/macro-inc/macro/pull/11316), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Discarding a draft with Cmd+Shift+, (or . or D) did not move its row until the server confirmed the delete. From the list, the row left Drafts 0.3 to 0.7 s after that confirmation, 1.1 to 3.2 s after the key on dev. From the composer, the composer closed at once but the row stayed in Drafts until the same confirmation, 1.3 to 3.1 s, and once about three minutes while the queue held the write.

The delete is optimistic, but its optimistic thread still held the draft. A draft written on this device keeps its client handle, while the cached thread lists it under the server's ID, and the queued delete removed it from the thread by the handle, so nothing changed until the server's answer replaced the thread.

## Fix

- `draft-queue.ts`: the queued delete passes the cached draft record to the GraphQL delete, as the queued save already does.
- `graphql/draft.ts`, `graphql/optimistic-thread.ts`: the optimistic thread drops the draft under both its client handle and the cached record's ID, so the list re-evaluates without it as soon as the delete is queued.
- `draft-queue.test.ts`: a synced working copy whose handle differs from its server ID; the optimistic thread loses the draft. It fails without the change. No `draft-sync` scenario: that simulated world models the server, queue and storage, not the cached thread the list reads.
- `docs/agent-guide/email.md`: what to check.

With the server's delete held for 8 s in the browser, the row now leaves 1.3 s after the list shortcut and 0.8 s after the composer closes, where it used to wait the full 9 s. Against the live server the remaining time is the cache re-reading the list after the optimistic write, plus, from the list, reading a thread that is not cached yet to find its drafts; the server refuses a delete with a stale draft generation, so that read stays.

Left out on purpose: the queued save has the same handle mismatch when it rebuilds the optimistic thread (it can add a second draft entry until the save commits); this change does not touch saves.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/email/draft-queue.test.ts`
- `apps/web/src/lib/queries/email/graphql/draft.test.ts`

## Prior art

_not recorded_
