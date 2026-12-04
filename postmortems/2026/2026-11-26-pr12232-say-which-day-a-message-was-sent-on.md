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
source: enriched
---

# fix(channels): say which day a message was sent on

[#12232](https://github.com/macro-inc/macro/pull/12232), merged 2026-11-26.

## Symptom

Thread messages displayed a clock time without a day, making activity across multiple days look like one conversation on a single day.

## Root cause

Timestamp components chose their own display formats, and threads had no date separators.

## Fix

Use a shared message timestamp format with relative-day context and full-date tooltips. Refresh day labels at midnight and stop grouping messages across a day boundary.

## How it was found

_not recorded_

## Prevention

Cover dates and grouping in `message-time.test.ts`, `message-time.test.tsx`, and `message-grouping-meta.test.ts`.

## Prior art

None found.
