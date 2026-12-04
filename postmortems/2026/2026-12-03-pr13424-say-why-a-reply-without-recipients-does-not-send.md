---
pr: 13424
title: "fix(email): say why a reply without recipients does not send"
date: 2026-12-03
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/browser-test/playwright.app.config.ts"
  - "apps/web/src/features/email-compose/browser-test/recipient-hotkeys-fixture.tsx"
  - "apps/web/src/features/email-compose/browser-test/reply-no-recipients.app.e2e.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-sender-readiness.test.ts"
  - "apps/web/src/features/email-compose/views/reply-envelope.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): say why a reply without recipients does not send

[#13424](https://github.com/macro-inc/macro/pull/13424), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Pressing Send on a reply whose recipients were all removed raised only a toast, "Email failed to send. No recipients provided", which goes away after 4.5 s. Nothing else on the reply changed. Send stayed enabled, the desktop reply's folded "Replying to" line showed nobody, and the recipients stayed folded. So once the toast was gone, or if it was missed, nothing said why the reply hadn't been sent.

## Fix

The new-email composer is the precedent: a Send refused for want of a recipient shows "Please select at least one recipient" under To until someone is added.

- `email-compose/primitives/reply-composer.ts`: a refused Send records the refusal, opens the desktop reply's folded recipients through their own expanded state, and exposes `recipientError`. That reads the message while the refusal stands and the reply still has no recipients, and clears once someone is added. It replaces the toast. The refusal resets with the composer and when the reply type changes. The rule for what counts as a recipient is unchanged: To, Cc or Bcc.
- `email-compose/views/reply-envelope.tsx`, `reply-input.tsx`: the message shows under To in the desktop reply's open recipients, lined up with the field, and under the phone reply's To row. It has `role="alert"`, so screen readers announce it as they did the toast.
- Tests: the composer refuses the Send, opens the recipients, shows the message and then sends once a recipient is back (`reply-sender-readiness.test.ts`). A browser test on desktop and phone (`reply-no-recipients.app.e2e.ts`) removes the reply's recipient, folds the recipients, presses Send, and checks the message under To until someone is added. Both fail without the change. The shared fixture gains an opt-in `fullscreen` parameter for the phone's full-screen reply.
- `docs/agent-guide/email.md`: describes the refused Send.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/browser-test/playwright.app.config.ts`
- `apps/web/src/features/email-compose/browser-test/recipient-hotkeys-fixture.tsx`
- `apps/web/src/features/email-compose/browser-test/reply-no-recipients.app.e2e.ts`
- `apps/web/src/features/email-compose/primitives/reply-sender-readiness.test.ts`

## Prior art

_not recorded_
