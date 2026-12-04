---
pr: 9169
title: "fix(whatsapp): reject DMs to numbers not on WhatsApp instead of reporting unknown"
date: 2026-10-29
area: "whatsapp"
crates:
  - "web"
  - "whatsapp_session_service"
  - "whatsmeow"
paths:
  - "apps/web/src/features/external-chat/core/chat.ts"
  - "apps/web/src/features/external-chat/primitives/conversation.test.ts"
  - "crates/whatsmeow/src/errors.rs"
  - "crates/whatsmeow/src/send.rs"
  - "services/whatsapp_session_service/src/outbound/whatsapp.rs"
  - "services/whatsapp_session_service/src/outbound/whatsapp/test.rs"
severity: user-facing
source: backfilled
---

# fix(whatsapp): reject DMs to numbers not on WhatsApp instead of reporting unknown

[#9169](https://github.com/macro-inc/macro/pull/9169), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Direct-chat sends to a phone number with no WhatsApp LID failed before anything reached WhatsApp: the recipient lookup (usync) came back without a LID. The port raised that as a generic error, so the session service recorded the send as `unknown` ("may have been delivered") and the app said WhatsApp "didn't confirm this message". Senders retried, and each retry re-ran the lookup until WhatsApp answered `429 rate-overlimit`. On dev, every direct-chat send in the last three days ended `unknown` this way, while group sends were accepted.

## Fix

- `crates/whatsmeow`: port whatsmeow's `ErrRecipientNotOnWhatsApp` as `ClientError::RecipientNotOnWhatsApp` and return it when the server has no LID for a direct-chat recipient, as upstream does.
- `whatsapp_session_service` `rejected()`: reject that error as `recipient_not_on_provider`, and a 429 IQ error as `rate_limited`. Only the pre-send recipient queries are IQs, so neither can have delivered the message.
- `apps/web` external chat: word both codes ("This person isn't on WhatsApp, so this wasn't sent.", and a try-again-later message for rate limits).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/external-chat/primitives/conversation.test.ts`

## Prior art

_not recorded_
