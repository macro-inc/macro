---
pr: 8781
title: "fix(email): block sending an Outlook draft the provider rejected"
date: 2026-10-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/provider-rejected-draft.test.ts"
  - "apps/web/src/features/email-message/core/message-operation.ts"
severity: user-facing
source: backfilled
---

# fix(email): block sending an Outlook draft the provider rejected

[#8781](https://github.com/macro-inc/macro/pull/8781), merged 2026-10-25.

## Symptom

_not recorded_

## Root cause

When Outlook refuses to save a draft, its operation is FAILED with INVALID_CONTENT and the composer shows "Your mail provider could not save this draft". Send stayed enabled in that state. QA saw "Email sent" and then "Send failed before delivery" on Outlook forwards. Dev logs show the refused save is `POST /me/messages/{parent}/createReply` answered with 400 `ErrorInvalidOperation`.

## Fix

- `operationBlocksSending` in `message-operation.ts` now also blocks INVALID_CONTENT. Editing stays allowed. The next saved edit resets the operation to pending, which re-enables Send.
- Gmail drafts carry no mailbox operation, so they are unaffected.
- `provider-rejected-draft.test.ts` drives both composers. A rejected draft still saves edits but never reaches delivery. Gmail drafts and synchronized Outlook drafts still send.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/provider-rejected-draft.test.ts`

## Prior art

_not recorded_
