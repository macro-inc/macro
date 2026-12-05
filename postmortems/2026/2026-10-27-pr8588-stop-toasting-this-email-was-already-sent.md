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
source: enriched
---

# fix(email-compose): stop toasting "this email was already sent"

[#8588](https://github.com/macro-inc/macro/pull/8588), merged 2026-10-27.

## Symptom

Saving or discarding an email draft that had already been sent could show a redundant
notice. The same notice could appear when sent state arrived from elsewhere.

## Root cause

The email and reply composers emitted an alert while handling an already-sent outcome,
even though recovery already reset their draft state.

## Fix

`apps/web/src/features/email-compose/primitives/email-composer.ts` and
`reply-composer.ts` remove the plain alerts. `draft-persistence.ts` swallows the
already-sent discard rejection without a notice.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-compose/primitives/compose-persistence.test.ts`,
`draft-session-scenarios.test.ts`, and `send-schedule.test.ts` check quiet handling.
`browser-test/draft-recovery.browser.e2e.ts` also asserts the stale draft clears.

## Prior art

None found.
