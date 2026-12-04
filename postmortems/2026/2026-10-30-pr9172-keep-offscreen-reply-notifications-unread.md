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
source: backfilled
---

# fix(channels): keep offscreen reply notifications unread

[#9172](https://github.com/macro-inc/macro/pull/9172), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Virtualized channel rows marked reply notifications read as soon as they mounted, including replies outside the visible area. Opening or scrolling a channel could therefore clear Home unread dots before the replies were seen.

## Fix

- Mark automatic message notifications read only after a fresh intersection of the actual message with the visible scroll area, excluding floating headers and composers.
- Share observers across each list, preserve unread replies in hidden panes and background tabs, and apply the same behavior to expanded standalone threads. Explicit notification clicks and top-level channel reads keep their existing behavior.
- Add regression coverage for overscan, overlays, hidden panes, live notifications during scrolling, and foreground transitions. Record visibility-triggered reads in tracing and update the channel guide.

[Before/after browser evidence](https://gab-dev.tail90e751.ts.net/reply-read-proof/) uses the real virtualizer and read marker with synthetic notification data.

| Offscreen before | Offscreen after | Visible after scrolling |
| --- | --- | --- |
|  |  |  |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Channel/tests/create-channel-unread-navigation.test.tsx`
- `apps/web/src/features/notifications/browser-test/fixture.tsx`
- `apps/web/src/features/notifications/browser-test/index.html`
- `apps/web/src/features/notifications/browser-test/message-read.browser.e2e.ts`
- `apps/web/src/features/notifications/browser-test/playwright.config.ts`
- `apps/web/src/features/notifications/browser-test/scrollbar.tsx`
- `apps/web/src/features/notifications/browser-test/source.ts`
- `apps/web/src/features/notifications/browser-test/vite.config.ts`
- `apps/web/src/features/notifications/tests/mark-message-notifications.test.tsx`
- `apps/web/src/features/notifications/tests/message-read-visibility.tsx`

## Prior art

_not recorded_
