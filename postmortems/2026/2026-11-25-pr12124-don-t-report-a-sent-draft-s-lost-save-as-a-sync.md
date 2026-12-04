---
pr: 12124
title: "fix(email): don't report a sent draft's lost save as a sync failure"
date: 2026-11-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/email/draft-sync.fuzz.test.ts"
  - "apps/web/src/lib/queries/email/local-drafts.ts"
severity: user-facing
source: backfilled
---

# fix(email): don't report a sent draft's lost save as a sync failure

[#12124](https://github.com/macro-inc/macro/pull/12124), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

A draft could show a sync failure after it had been sent. The draft-sync fuzz test found it (`EMAIL_DRAFT_FUZZ_SEED=-1923414228 EMAIL_DRAFT_FUZZ_PATH=61`): the draft ends `unconfirmed`, and `email_draft.sync_failed` is reported with cause `queue-entry-missing`, under faults that should pass silently. It is not a regression. The seed fails at #10267, which added the fuzz test, and at every commit since; CI's random seeds had not hit this case before.

## Fix

A save still on the wire when its draft is sent loses to that send. `onMutationAttemptResult` ignores its result because the send owns the draft (`ownedBySend`), and the queue drops the entry. The draft's local copy stays `queued`, with that save as its latest attempt, until the send completes and removes the copy. If the page reloads in between, the queue's startup reconciliation (`prepare()`) finds an admitted, `queued` copy with no queue entry, marks it `unconfirmed` and reports the failure.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/email/draft-sync.fuzz.test.ts`

## Prior art

_not recorded_
