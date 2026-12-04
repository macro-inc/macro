---
pr: 8805
title: "fix(email-compose): preview the reply signature above the quoted text"
date: 2026-10-30
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/primitives/queued-send-notice.ts"
  - "apps/web/src/features/email-compose/queries/send-progress.test.ts"
  - "apps/web/src/features/email-compose/queries/send-progress.ts"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/features/email-compose/views/reply-signature-order.test.tsx"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
severity: user-facing
source: backfilled
---

# fix(email-compose): preview the reply signature above the quoted text

[#8805](https://github.com/macro-inc/macro/pull/8805), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Sending a reply or forward inserts the signature above the quoted thread. This holds for Gmail and Outlook and for immediate, scheduled and outbox sends. The desktop reply composer showed the signature preview below the quote controls and attachments, so users saw a different layout from the one their recipients get. The mobile composer already placed it above the quote controls.

Depends on #8798, #8799, #8802, #8803 and #8804. This branch includes their commits until they merge.

## Fix

```text
Sent message      Desktop reply, before     Desktop reply, after
message           message                   message
signature         quote control             signature
quoted thread     attachments               quote control
                  signature                 attachments
                  send bar                  send bar
```

`SignaturePreparation::apply` inserts the signature before the first `.macro_quote` on every send path. Gmail sends that HTML as MIME, and Outlook sends it as `createReply`'s `message.body`. The preview now follows the same order.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/queries/send-progress.test.ts`
- `apps/web/src/features/email-compose/views/reply-signature-order.test.tsx`

## Prior art

_not recorded_
