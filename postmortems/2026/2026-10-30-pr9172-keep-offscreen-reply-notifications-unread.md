---
pr: 9172
title: "fix(channels): keep offscreen reply notifications unread"
date: 2026-10-30
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/src/features/channel/Channel/tests/create-channel-unread-navigation.test.tsx"
  - "apps/web/src/features/channel/Thread/ChannelThread.tsx"
  - "apps/web/src/features/channel/Thread/ThreadReplyList.tsx"
  - "apps/web/src/features/notifications/browser-test/fixture.tsx"
  - "apps/web/src/features/notifications/browser-test/index.html"
  - "apps/web/src/features/notifications/browser-test/message-read.browser.e2e.ts"
  - "apps/web/src/features/notifications/browser-test/playwright.config.ts"
  - "apps/web/src/features/notifications/browser-test/scrollbar.tsx"
  - "apps/web/src/features/notifications/browser-test/source.ts"
  - "apps/web/src/features/notifications/browser-test/vite.config.ts"
  - "apps/web/src/features/notifications/components/MarkMessageNotifications.tsx"
  - "apps/web/src/features/notifications/components/MessageReadVisibility.tsx"
  - "apps/web/src/features/notifications/primitives/create-message-read-visibility.ts"
  - "apps/web/src/features/notifications/tests/mark-message-notifications.test.tsx"
  - "apps/web/src/features/notifications/tests/message-read-visibility.tsx"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): keep offscreen reply notifications unread

[#9172](https://github.com/macro-inc/macro/pull/9172), merged 2026-10-30.

## Symptom

Opening or scrolling a channel could mark unseen replies read and clear their unread indicators.

## Root cause

Virtualized reply rows marked notifications read when mounted, including rows in overscan or behind floating controls.

## Fix

`ThreadList.tsx` and `ChannelThread.tsx` set up shared visibility observers. `ThreadReplyList.tsx` supplies the actual message element so automatic reads require an intersection with the unobscured visible area.

## How it was found

_not recorded_

## Prevention

`features/notifications/browser-test/message-read.browser.e2e.ts` and `features/notifications/tests/mark-message-notifications.test.tsx` cover visibility-gated reads, including overscan and hidden surfaces.

## Prior art

None found.
