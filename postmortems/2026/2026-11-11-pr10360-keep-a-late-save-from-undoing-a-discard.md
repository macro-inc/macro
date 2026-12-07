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
source: enriched
---

# fix(email): keep a late save from undoing a discard

[#10360](https://github.com/macro-inc/macro/pull/10360), merged 2026-11-11.

## Symptom

A discarded email draft could reappear, followed by a failed discard on the next app load.

## Root cause

The closing composer's delayed save and its discard shared a queue key. The late save replaced the delete and was then dropped as obsolete.

## Fix

Make `saveEmailDraftQueued` yield when the draft is being discarded and preserve a discard request for that revision. Update the client test queue to model coalescing for the same draft.

## How it was found

_not recorded_

## Prevention

`draft-queue.test.ts` and `draft-sync.scenarios.test.ts` cover discarding a draft with a queued or late save.

## Prior art

None found.
