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
source: enriched
---

# fix(email): say why a reply without recipients does not send

[#13424](https://github.com/macro-inc/macro/pull/13424), merged 2026-12-03.

## Symptom

Sending a reply with no recipients showed a short-lived toast but left the folded address fields closed and no persistent explanation.

## Root cause

`createReplyComposer` handled the empty To, Cc, and Bcc check only through a transient toast.

## Fix

`reply-composer.ts` records the refusal and expands the address fields. `reply-envelope.tsx` and `reply-input.tsx` show `recipientError` below To until a recipient is added.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-compose/primitives/reply-sender-readiness.test.ts` and `browser-test/reply-no-recipients.app.e2e.ts` cover refusal, field expansion, and clearing the error.

## Prior art

None found.
