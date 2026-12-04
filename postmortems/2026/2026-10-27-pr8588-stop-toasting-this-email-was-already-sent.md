---
pr: 8588
title: "fix(email-compose): stop toasting \"this email was already sent\""
date: 2026-10-27
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/browser-test/draft-recovery-fixture.tsx"
  - "apps/web/src/features/email-compose/browser-test/draft-recovery.browser.e2e.ts"
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-persistence.ts"
  - "apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/send-schedule.test.ts"
severity: user-facing
source: backfilled
---

# fix(email-compose): stop toasting "this email was already sent"

[#8588](https://github.com/macro-inc/macro/pull/8588), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

Users get a "This email was already sent" toast that tells them nothing they
can act on. The email and reply composers show it (or "This reply was already
sent") whenever they find out their draft has already gone out, and in every
case they already reset themselves. The standalone composer also opens the
sent thread.

The toast fires on three triggers:

- A save is rejected. A direct or background-queued draft save comes back
  with `DRAFT_ALREADY_SENT`, including the save that runs just before Send.
- A discard is rejected. Deleting the draft fails because the server says it
  was already sent.
- The draft shows up as sent. The composer sees its draft become `sent` while
  it isn't sending and has no unsaved edits (sent from another tab, another
  device or a second composer).

## Fix

- Remove the plain "already sent" alert from all three triggers in
  `email-composer.ts` and `reply-composer.ts`.
- `deleteDraftForDiscard` (`draft-persistence.ts`) now ignores the already-sent
  rejection without showing a toast, so it no longer takes `notices` or a
  message.
- Keep the toasts that carry information: the "your newer text was kept as a
  new draft" notices, "Scheduled email sent", the unschedule and undo-send
  "too late" errors, and the Send button's "already been sent" tooltip.
- Tests now check that no alert fires. The draft-recovery browser fixture
  exposes `hasDraft`, so the e2e test checks that the composer actually drops
  the draft. It used to rely on the toast for that.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/browser-test/draft-recovery-fixture.tsx`
- `apps/web/src/features/email-compose/browser-test/draft-recovery.browser.e2e.ts`
- `apps/web/src/features/email-compose/primitives/compose-persistence.test.ts`
- `apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts`
- `apps/web/src/features/email-compose/primitives/send-schedule.test.ts`

## Prior art

_not recorded_
