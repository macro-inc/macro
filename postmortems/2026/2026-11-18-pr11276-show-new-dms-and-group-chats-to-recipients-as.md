---
pr: 11276
title: "fix(channels): show new DMs and group chats to recipients as unread"
date: 2026-11-18
area: "channels"
crates:
  - "channels"
  - "scheduled_action"
  - "web"
paths:
  - "apps/web/src/features/channels-view/components/rail/next/collapsed-unread-channels.ts"
  - "apps/web/src/features/channels-view/core/channel-types.ts"
  - "apps/web/src/features/channels-view/queries.ts"
  - "apps/web/src/lib/queries/channel/by-ids.ts"
  - "apps/web/src/lib/queries/channel/notification-refresh.test.ts"
  - "apps/web/src/lib/queries/channel/notification-refresh.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-channel-list-updates.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-channel-list-updates.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "crates/channels/AGENTS.md"
  - "crates/channels/src/domain/message_delivery.rs"
  - "crates/channels/src/domain/message_delivery/test.rs"
  - "crates/channels/src/domain/models.rs"
  - "crates/channels/src/domain/service/test.rs"
  - "crates/channels/src/domain/side_effects.rs"
  - "crates/channels/src/domain/side_effects/test.rs"
  - "crates/channels/src/inbound/toolset/test.rs"
  - "crates/channels/src/outbound/notification_sender/test.rs"
  - "crates/channels/src/outbound/pg_channels_repo.rs"
  - "crates/scheduled_action/src/outbound/event_content/routine_event/test.rs"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): show new DMs and group chats to recipients as unread

[#11276](https://github.com/macro-inc/macro/pull/11276), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

A DM or group chat now comes into existence with its first message. Its recipient often saw nothing: the conversation was missing from their Chat list until a reload, and its first message raised no unread dot, no Chat badge, and only a "sent you a message / Open macro to continue" push, while Cmd+K already found it. Two causes:

- **No unread notification.** The first message of a new conversation was delivered only as a `channel_invite`. Unread dots, the Chat badge and read marking count message notifications (`channel_message_send` and mentions), so that message never counted as unread. Every later message in the same DM does.
- **The list misses the new row under replica lag.** The new channel reaches the client over `soupUpdates`, which is hydrated from the primary, but channel lists are server pages read from the read replica and are not kept current from the normalized cache. The list read the push triggers can come back from a replica that has not replayed the channel yet, and nothing reads the list again. On dev, with that read rewritten over CDP to drop the new channel for 30 s (a lagging replica), the row was still missing 86 s after the send. Without the rewrite the row appears within a second.

## Fix

```
first message ─► channels side effects
                  DM or unnamed group chat: account holders  → channel_message_send (unread, badge, push with text)
                                            no account        → channel_invite (email)
                  named channel:            unchanged invite

soupUpdates push: channel created < 5 min ago, viewer is a member
  └► ChannelNotificationRefresh.expectChannel(id, type)
       for each mounted first page whose list shows that type:
         read; channel missing? read again after 1, 2, 4, 8, 16, 16 s, at most 60 s, stop once it is there
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/channel/notification-refresh.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-channel-list-updates.test.ts`

## Prior art

_not recorded_
