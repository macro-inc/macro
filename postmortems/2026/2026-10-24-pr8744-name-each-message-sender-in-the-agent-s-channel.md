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
source: backfilled
---

# fix(channels): name each message sender in the agent's channel reads

[#8744](https://github.com/macro-inc/macro/pull/8744), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

On dev on October 24, gabtest3 asked their agent about an event Gab shared in their DM. The agent said the message "came from user@example.com, not Pine Martin", although Pine Martin is that account's display name: the DM is named after it and the app shows it on every message. The agent's channel read tools returned only `senderId` (`macro|user@example.com`), so the agent had the email and no name to match it to.

## Fix

`ReadChannelMessages`, `ReadChannelThread` and `ReadChannelMessageContext` now return `senderName` next to `senderId` on every message and reply, preview replies included. It is the name the app shows for that sender, in the same order the message carries it:

```
imported author's name → bot's name → call guest's name → person's profile name (first last)
```

Each call gathers the people among the messages it returns and resolves them in one lookup, through a new `ChannelService::get_user_display_names` backed by the repository's existing `load_user_display_names` query (the same `first last`, skip `N/A` rule the DM and private-channel names use). A person without a profile name has no `senderName` and is known by `senderId` alone, as before. If the lookup fails, the read still succeeds without names and logs a warning; naming is an enrichment, not part of the read.

The field follows `ReadDiscussion`'s `authorName` (optional, omitted when absent). `senderId`'s description now says it is `macro|<email>` for a person, and `senderName`'s says it is the same sender, so the agent can tie the two together.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
