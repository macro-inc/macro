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
source: backfilled
---

# fix(channels): count unseen invites as unread in the Chat sidebar

[#11647](https://github.com/macro-inc/macro/pull/11647), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

Being added to a channel creates an invite notification. The notifications inbox lists an unseen invite on the channel's top-level row, so it lights the Chat icon's unread dot. The Chat sidebar never marked that channel unread, though, not even in a collapsed section with **Unread when collapsed** on, and opening the channel never marked the invite seen. The dot stayed on with no channel to explain it until the invite was cleared from Notifications. One affected account held over a hundred unseen invites, a third of them on channels opened after the invite arrived.

## Fix

Three places disagreed about whether an unseen invite is unread:

```
                                   before   after   drives
notifications inbox (row rules)    yes      yes     the Chat unread dot
topLevelMessagesOnly filter        no       yes     the sidebar row's unread state
Chat's open-time read marking      skips    marks   whether visiting clears it
```

The inbox is the reference: the Chat dot is defined to match what Notifications lists as unread, so the sidebar's unread evidence and the open path move to it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/utils.test.ts`
- `apps/web/src/features/notifications/top-level-channel-notification.test.ts`
- `apps/web/src/lib/queries/channel/unread-cache.test.ts`

## Prior art

_not recorded_
