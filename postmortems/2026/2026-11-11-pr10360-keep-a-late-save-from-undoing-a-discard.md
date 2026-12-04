---
pr: 10360
title: "fix(email): keep a late save from undoing a discard"
date: 2026-11-11
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/core/local-draft.ts"
  - "apps/web/src/lib/queries/email/draft-queue.test.ts"
  - "apps/web/src/lib/queries/email/draft-queue.ts"
  - "apps/web/src/lib/queries/email/draft-sync.scenarios.test.ts"
  - "apps/web/src/lib/queries/email/local-drafts.test.ts"
  - "apps/web/src/lib/queries/email/local-drafts.ts"
  - "apps/web/src/lib/queries/email/tests/draft-sync-queue.ts"
  - "docs/architecture/email.md"
severity: user-facing
source: backfilled
---

# fix(email): keep a late save from undoing a discard

[#10360](https://github.com/macro-inc/macro/pull/10360), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

A discarded email draft could come back, and the next app load then reported
a failed discard for it.

A save and a discard of one draft share a queue key, so whichever is queued
last replaces the other. A save could be queued after the discard it predates:
a composer that closes flushes its last edit behind any save still on the wire,
and the draft can be reopened and discarded before that flush runs. The flush
replaced the queued delete and was then dropped as obsolete. Nothing deleted
the draft, and its working copy stayed hidden as `deleting`.

The whole-client draft tests did not catch this because their simulated cache
queue kept no records. A discard after a draft's first save was keyed by the
draft's server id there and never coalesced with the draft's saves, unlike the
real cache.

## Fix

- `local-drafts.ts`, `draft-queue.ts`: a save that finds a discard on record
  for its revision is not queued. Only an edit, which makes a new revision,
  withdraws a discard request; beginning a save no longer does. A skipped save
  logs `email_draft.save_yielded_to_discard`.
- `tests/draft-sync-queue.ts`: the simulated queue keeps each draft's confirmed
  record under its queued writes and reports the key the draft's writes coalesce
  under, as the engine does.
- `draft-sync.scenarios.test.ts`: two scenarios, one for coalescing after the
  first save and one for the displaced discard. The second fails without the
  fix.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/email/draft-queue.test.ts`
- `apps/web/src/lib/queries/email/draft-sync.scenarios.test.ts`
- `apps/web/src/lib/queries/email/local-drafts.test.ts`
- `apps/web/src/lib/queries/email/tests/draft-sync-queue.ts`

## Prior art

_not recorded_
