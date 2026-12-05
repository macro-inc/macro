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
source: enriched
---

# fix(email): bring a trashed email back once on an Undo the cache could not predict

[#13234](https://github.com/macro-inc/macro/pull/13234), merged 2026-12-03.

## Symptom

Undoing email Trash could briefly restore a row, hide it again, then restore it after the server replied.

## Root cause

A missing cache restore snapshot left Undo without a prediction. Releasing the Trash hold immediately let a stale page show the row before the pending Trash prediction hid it again.

## Fix

`mailbox-state.ts` keeps the relevant hold when a restore prediction is unavailable. `trash-visibility.ts` releases only the holds captured by that Undo when its restore settles.

## How it was found

_not recorded_

## Prevention

`mailbox-state.test.ts` and `organise-state.spec.ts` cover the missing restore snapshot and row behavior.

## Prior art

- [#12922](https://github.com/macro-inc/macro/pull/12922): Kept bulk Trash rows from flashing back into the inbox.
- [#13026](https://github.com/macro-inc/macro/pull/13026): Added immediate row restoration on Undo.
