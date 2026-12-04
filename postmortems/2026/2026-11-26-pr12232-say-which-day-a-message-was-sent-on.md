---
pr: 12232
title: "fix(channels): say which day a message was sent on"
date: 2026-11-26
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pr/component/GithubMessageView.tsx"
  - "apps/web/src/features/channel/Channel/message-grouping-meta.ts"
  - "apps/web/src/features/channel/Channel/tests/message-grouping-meta.test.ts"
  - "apps/web/src/features/channel/Message/ActionMenu.tsx"
  - "apps/web/src/features/channel/Message/ChannelCreatedIndicator.tsx"
  - "apps/web/src/features/channel/Message/ChannelMessage.tsx"
  - "apps/web/src/features/channel/Message/DateDivider.tsx"
  - "apps/web/src/features/channel/Message/NewDivider.tsx"
  - "apps/web/src/features/channel/Message/Timestamp.tsx"
  - "apps/web/src/features/channel/StandaloneThread/ParentMessage.tsx"
  - "apps/web/src/features/channel/StandaloneThread/Replies.tsx"
  - "apps/web/src/features/channel/Thread/ThreadCollapsedIndicator.tsx"
  - "apps/web/src/features/channel/components/AccessRequestActivityRow.tsx"
  - "apps/web/src/features/channel/components/MessageTime.tsx"
  - "apps/web/src/features/channel/components/SystemActivityRow.tsx"
  - "apps/web/src/features/channel/components/tests/message-time.test.tsx"
  - "apps/web/src/features/external-chat/views/external-chat-view.tsx"
  - "apps/web/src/lib/core/comments/discussion/Discussion.tsx"
  - "apps/web/src/lib/core/signal/currentDay.ts"
  - "apps/web/src/lib/core/tests/message-time.test.ts"
  - "apps/web/src/lib/core/util/date.ts"
  - "apps/web/src/lib/core/util/time.ts"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(channels): say which day a message was sent on

[#12232](https://github.com/macro-inc/macro/pull/12232), merged 2026-11-26.

## Symptom

_not recorded_

## Root cause

A message only said what time it was sent, not which day. The timeline has a line between days, but threads don't, so a thread that ran for two weeks read like one afternoon: `3:02 PM`, `10:23 AM`, `10:27 AM`, `11:58 PM`.

## Fix

Every message now says its day:

| Sent | Shows |
| --- | --- |
| Today | `2:33 PM` |
| Yesterday | `Yesterday at 11:47 PM` |
| Earlier | `11/6/26, 2:33 PM` |

- The date order and the 12 or 24-hour clock are the browser's own: the last one is `06.11.26, 14:33` in German.
- It applies wherever a message shows its time: the timeline, thread replies, the toolbar over a grouped message, system rows, standalone threads, comments, call chat, and external chat. The `format` and `compact` props that let each place pick its own are gone.
- Hovering a time shows the whole date, in the shared tooltip instead of a native `title`.
- Times and day lines move on at midnight while the app stays open (`useCurrentDay`).
- The day lines stay. They say Yesterday now, and the same weekday last week is named by its date: it could be named by the weekday today has.
- A message no longer joins the previous one's group across midnight, because a grouped message shows no time. In a standalone thread preview that counts as a new group.

Routines use the same day names for past runs and keep their words; only the last-week fix reaches them.

Created with Claude Opus 5.5 in Claude Code.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Channel/tests/message-grouping-meta.test.ts`
- `apps/web/src/features/channel/components/tests/message-time.test.tsx`
- `apps/web/src/lib/core/tests/message-time.test.ts`

## Prior art

_not recorded_
