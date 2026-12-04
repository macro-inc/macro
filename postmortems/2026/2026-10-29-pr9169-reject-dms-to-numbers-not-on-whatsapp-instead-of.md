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
source: enriched
---

# fix(whatsapp): reject DMs to numbers not on WhatsApp instead of reporting unknown

[#9169](https://github.com/macro-inc/macro/pull/9169), merged 2026-10-29.

## Symptom

A WhatsApp DM to an unregistered number could appear to have an unknown delivery outcome. Repeated retries could hit the provider rate limit.

## Root cause

The WhatsApp client returned a generic error for the missing recipient identifier before any send occurred. The session service mapped the generic failure to the unknown outcome.

## Fix

Return a typed recipient error from `whatsmeow/src/send.rs`. Map it and provider lookup rate limits to explicit rejections in the session service and show corresponding external chat messages.

## How it was found

_not recorded_

## Prevention

Add rejection classification coverage in `services/whatsapp_session_service/src/outbound/whatsapp/test.rs` and user-facing messaging coverage in `features/external-chat/primitives/conversation.test.ts`.

## Prior art

None found.
