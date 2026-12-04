---
pr: 7827
title: "fix(channel): unread notification pill"
date: 2026-10-09
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/src/features/channel/Channel/create-channel-unread-navigation.ts"
  - "apps/web/src/features/channel/Channel/create-unread-destination-registry.ts"
  - "apps/web/src/features/channel/Channel/tests/ChannelUnreadNotifications.test.tsx"
  - "apps/web/src/features/channel/Channel/tests/create-channel-unread-navigation.test.tsx"
  - "apps/web/src/features/channel/Channel/tests/create-unread-destination-registry.test.tsx"
  - "apps/web/src/features/channel/Channel/tests/thread-list-pagination.test.tsx"
  - "apps/web/src/features/channel/Channel/tests/unread-thread-navigation.test.ts"
  - "apps/web/src/features/channel/Channel/unread-thread-navigation.ts"
  - "apps/web/src/features/channel/Thread/ChannelThread.tsx"
  - "apps/web/src/features/channel/Thread/ThreadCollapsedIndicator.tsx"
  - "apps/web/src/features/channel/Thread/ThreadReplyList.tsx"
  - "apps/web/src/features/channel/Thread/create-thread-reply-view.ts"
  - "apps/web/src/features/channel/Thread/message-element-lifecycle.ts"
  - "apps/web/src/features/channel/Thread/tests/create-thread-reply-view.test.ts"
  - "apps/web/src/features/channel/Thread/types.ts"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: backfilled
---

# fix(channel): unread notification pill

[#7827](https://github.com/macro-inc/macro/pull/7827), merged 2026-10-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When an unread notification is within a thread whose parent is on-screen, but whose actual message is hidden by the thread collapser, we no longer show the unread pill. Instead we mark the collapser button as unread. Additionally we fix a bug where new messages that were received would not get correctly hidden when a thread was collapsed.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Channel/tests/ChannelUnreadNotifications.test.tsx`
- `apps/web/src/features/channel/Channel/tests/create-channel-unread-navigation.test.tsx`
- `apps/web/src/features/channel/Channel/tests/create-unread-destination-registry.test.tsx`
- `apps/web/src/features/channel/Channel/tests/thread-list-pagination.test.tsx`
- `apps/web/src/features/channel/Channel/tests/unread-thread-navigation.test.ts`
- `apps/web/src/features/channel/Thread/tests/create-thread-reply-view.test.ts`

## Prior art

_not recorded_
