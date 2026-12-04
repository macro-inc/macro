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
source: enriched
---

# fix(channel): unread notification pill

[#7827](https://github.com/macro-inc/macro/pull/7827), merged 2026-10-09.

## Symptom

The unread pill could appear for a reply hidden inside an on-screen collapsed thread.
New replies could also show through a collapsed thread.

## Root cause

Unread navigation tracked message destinations without accounting for the collapsed
thread's visible disclosure, and collapse handling did not reliably hide incoming
replies.

## Fix

`apps/web/src/features/channel/Channel/` registers message and disclosure elements as
unread destinations and groups unread IDs by thread. The visible collapser represents
hidden unread replies, and timeline layout updates when destinations mount or unmount.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Channel/tests/ChannelUnreadNotifications.test.tsx` and
the unread navigation and destination registry tests in the same directory cover
destinations and pill visibility.
`apps/web/src/features/channel/Thread/tests/create-thread-reply-view.test.ts` covers the
thread view.

## Prior art

- [#7189](https://github.com/macro-inc/macro/pull/7189): Also changes how unread channel notifications are surfaced.
