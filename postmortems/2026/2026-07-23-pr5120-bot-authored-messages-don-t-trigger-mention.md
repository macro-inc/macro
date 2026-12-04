---
pr: 5120
title: "fix(channels): bot-authored messages don't trigger mention notifications in document_cognition_service"
date: 2026-07-23
area: "channels"
crates:
  - "channels"
  - "document_cognition_service"
paths:
  - "crates/channels/src/domain/service.rs"
  - "crates/channels/src/domain/side_effects/test.rs"
  - "services/document_cognition_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(channels): bot-authored messages don't trigger mention notifications in document_cognition_service

[#5120](https://github.com/macro-inc/macro/pull/5120), merged 2026-07-23.

## Symptom

A user mentioned by a bot's channel message received no mention notification when the message was posted through the cognition service.

## Root cause

The cognition service built its chat tool context with `NoopChannelEventDispatcher`. `MessagePosted` therefore never reached `ChannelSideEffectService` even though the mention was persisted.

## Fix

Wire a real `ChannelSideEffectService` through `build_channel_tool_context_with_dispatcher` in `services/document_cognition_service/src/main.rs`. Supply `NoopChannelContactsDispatcher` for the host's unused contacts path.

## How it was found

A user reported the difference between bot-authored and human-authored mentions.

## Prevention

`crates/channels/src/domain/side_effects/test.rs` adds `bot_message_with_user_mention_sends_mention_notification`.

## Prior art

None found.
