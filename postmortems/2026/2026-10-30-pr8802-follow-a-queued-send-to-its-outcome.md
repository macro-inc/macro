---
pr: 8802
title: "fix(email-compose): follow a queued send to its outcome"
date: 2026-10-30
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-transfer-identity.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/queued-send-notice.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/send-outcome.test.ts"
  - "apps/web/src/features/email-compose/primitives/send-schedule.test.ts"
  - "apps/web/src/features/email-compose/queries/send-progress.test.ts"
  - "apps/web/src/features/email-compose/queries/send-progress.ts"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/lib/queries/email/thread.ts"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
severity: user-facing
source: enriched
---

# fix(email-compose): follow a queued send to its outcome

[#8802](https://github.com/macro-inc/macro/pull/8802), merged 2026-10-30.

## Symptom

The composer could report a queued email as sent, expire Undo too soon, and mark the thread done before delivery acceptance.

## Root cause

The composer treated an outbox write as completion and used a fixed notice timeout instead of the server's acceptance deadline.

## Fix

`email-composer.ts` follows the queued attempt through `watchEmailSendProgress`. `queued-send-notice.ts` handles acceptance, failure, and unconfirmed delivery, and uses the accepted undo deadline.

## How it was found

_not recorded_

## Prevention

`primitives/send-outcome.test.ts` and `queries/send-progress.test.ts` cover the queued send lifecycle. Draft transfer and scheduling tests also change.

## Prior art

None found.
