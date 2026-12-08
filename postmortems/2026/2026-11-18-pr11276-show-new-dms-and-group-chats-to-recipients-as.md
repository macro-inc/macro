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
source: enriched
---

# fix(channels): show new DMs and group chats to recipients as unread

[#11276](https://github.com/macro-inc/macro/pull/11276), merged 2026-11-18.

## Symptom

A new DM or group chat could be missing from the recipient's Chat list and show no unread badge for its first message.

## Root cause

The first message only generated an invitation notification. The client could also refresh a replica-backed list before the new conversation arrived on the replica.

## Fix

Channel delivery emits a message notification for the first DM or group message. `notification-refresh.ts` retries relevant first-page reads when a recently pushed channel has yet to appear.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/channel/notification-refresh.test.ts` and `apps/web/src/lib/service-clients/service-storage/graphql-channel-list-updates.test.ts` cover expected channels and targeted retries.

## Prior art

None found.
