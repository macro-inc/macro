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
source: enriched
---

# fix(email): block sending an Outlook draft the provider rejected

[#8781](https://github.com/macro-inc/macro/pull/8781), merged 2026-10-25.

## Symptom

An Outlook draft rejected by the provider could still be submitted and show a success toast before delivery failed.

## Root cause

`operationBlocksSending` in `message-operation.ts` did not block an operation with `INVALID_CONTENT`.

## Fix

Block send for the rejected content issue while retaining editability. A saved correction can replace the failed operation and allow sending again.

## How it was found

QA observed the conflicting toasts, and dev logs showed the provider rejecting the draft save with a 400.

## Prevention

`provider-rejected-draft.test.ts` drives both composers and covers save/edit behavior without delivery for rejected drafts.

## Prior art

None found.
