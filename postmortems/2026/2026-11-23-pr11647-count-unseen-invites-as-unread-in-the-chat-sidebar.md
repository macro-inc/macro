---
pr: 11647
title: "fix(channels): count unseen invites as unread in the Chat sidebar"
date: 2026-11-23
area: "channels"
crates:
  - "notification"
  - "web"
paths:
  - ".sqlx/query-258f981ccb19a7c6f4dc40f98587c5479ff360b7160221baa310a600cd5daeb4.json"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/notifications/top-level-channel-notification.test.ts"
  - "apps/web/src/features/notifications/top-level-channel-notification.ts"
  - "apps/web/src/lib/queries/channel/unread-cache.test.ts"
  - "apps/web/src/lib/queries/channel/unread-cache.ts"
  - "crates/notification/AGENTS.md"
  - "crates/notification/src/outbound/entity_notifications.rs"
  - "crates/notification/src/outbound/entity_notifications/test.rs"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): count unseen invites as unread in the Chat sidebar

[#11647](https://github.com/macro-inc/macro/pull/11647), merged 2026-11-23.

## Symptom

Unseen channel invites lit the Chat badge without marking the channel row unread. Opening the channel did not clear the invite.

## Root cause

Sidebar unread filtering and open-time read marking excluded invite notifications that the Notifications inbox counted.

## Fix

Include unseen invites in the sidebar's top-level notification evidence and mark them on channel open. Align sidebar and global Chat unread state.

## How it was found

_not recorded_

## Prevention

Cover notification eligibility and read marking in `top-level-channel-notification.test.ts`, `next-soup/utils.test.ts`, `unread-cache.test.ts`, and `crates/notification/src/outbound/entity_notifications/test.rs`.

## Prior art

None found.
