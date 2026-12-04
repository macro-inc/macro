---
pr: 12530
title: "fix(notifications): name a channel from a notification before it loads"
date: 2026-11-30
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/previewTarget.ts"
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/block-channel/component/channel-block-name.test.tsx"
  - "apps/web/src/features/block-channel/component/channel-block-name.ts"
  - "apps/web/src/features/block-channel/utils/link.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/notifications-inbox/open-notification-in-split.test.ts"
  - "apps/web/src/features/notifications-inbox/open-notification-in-split.ts"
  - "apps/web/src/features/notifications-inbox/primitives/row-entity.ts"
  - "apps/web/src/features/notifications-inbox/views/inbox-preview-target.test.ts"
  - "apps/web/src/features/notifications-inbox/views/inbox-preview-target.ts"
  - "apps/web/src/features/notifications/notification-metadata.ts"
  - "apps/web/src/features/notifications/notification-navigation.ts"
  - "apps/web/src/features/notifications/tests/channel-notification-navigation.test.ts"
severity: user-facing
source: backfilled
---

# fix(notifications): name a channel from a notification before it loads

[#12530](https://github.com/macro-inc/macro/pull/12530), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

A channel opened from a notification is titled "New Channel" until the channel directory answers, although the notification row already names the channel. On dev, opening a channel from the Notifications inbox on a fresh load showed "New Channel" for about ten seconds with a healthy cache, and for as long as the local cache stalled when its reads were held. Phones show the same thing when a notification opens the channel in its own pane.

## Fix

The channel block (the view the Notifications inbox previews inline, and the one phones open for a channel) now shows the name its opener gave it until the directory names the channel. The directory's name always wins once it loads, as `useChannelName` already does for its fallback.

```
notification ──getNotificationChannelName──▶ name
  inbox preview (desktop) ─▶ PreviewBlockTarget.fallbackName ─┐
  split open (phone, stacks, rows, toasts, native taps)       ├─▶ useChannelBlockName ─▶ title, file menu, Invite
     ─▶ split entry state (in memory, never the URL) ─────────┘   (directory name ?? opener's name)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-channel/component/channel-block-name.test.tsx`
- `apps/web/src/features/notifications-inbox/open-notification-in-split.test.ts`
- `apps/web/src/features/notifications-inbox/views/inbox-preview-target.test.ts`
- `apps/web/src/features/notifications/tests/channel-notification-navigation.test.ts`

## Prior art

_not recorded_
