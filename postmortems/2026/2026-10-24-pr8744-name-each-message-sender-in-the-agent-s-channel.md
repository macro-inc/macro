---
pr: 8744
title: "fix(channels): name each message sender in the agent's channel reads"
date: 2026-10-24
area: "channels"
crates:
  - "channels"
  - "teams"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/channels/AGENTS.md"
  - "crates/channels/src/domain/ports.rs"
  - "crates/channels/src/domain/service.rs"
  - "crates/channels/src/domain/service/test.rs"
  - "crates/channels/src/inbound/axum_router/test.rs"
  - "crates/channels/src/inbound/toolset.rs"
  - "crates/channels/src/inbound/toolset/read_channel_message_context.rs"
  - "crates/channels/src/inbound/toolset/read_channel_messages.rs"
  - "crates/channels/src/inbound/toolset/read_channel_thread.rs"
  - "crates/channels/src/inbound/toolset/test.rs"
  - "crates/channels/src/inbound/toolset/types.rs"
  - "crates/channels/src/inbound/toolset/types/test.rs"
  - "crates/channels/src/outbound/pg_channels_repo.rs"
  - "crates/teams/src/domain/team_service/test.rs"
severity: user-facing
source: enriched
---

# fix(channels): name each message sender in the agent's channel reads

[#8744](https://github.com/macro-inc/macro/pull/8744), merged 2026-10-24.

## Symptom

An agent could misidentify the sender of a channel message when it knew the sender by display name.

## Root cause

Channel read tools returned `senderId` without returning the display name shown by the app.

## Fix

Return `senderName` for messages and replies, preserving imported, bot, guest, and profile names in that precedence. Resolve profile names in one `ChannelService::get_user_display_names` call, and omit names rather than failing the read on lookup error.

## How it was found

A development DM read produced an incorrect distinction between a sender ID and that sender's display name.

## Prevention

`crates/channels/src/domain/service/test.rs` and the channel tool tests are updated for the sender-name lookup.

## Prior art

None found.
