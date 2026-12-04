---
pr: 10256
title: "fix(calls): show call chat messages on meeting pages"
date: 2026-11-10
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/GlobalAppState.tsx"
  - "apps/web/src/features/channel/Call/chat/browser-test/call-chat.browser.e2e.ts"
  - "apps/web/src/features/channel/Call/chat/browser-test/call-chat.tsx"
  - "apps/web/src/features/channel/Channel/tests/create-channel-unread-navigation.test.tsx"
  - "apps/web/src/features/notifications/components/MarkMessageNotifications.tsx"
  - "apps/web/src/features/notifications/tests/mark-message-notifications.test.tsx"
severity: user-facing
source: backfilled
---

# fix(calls): show call chat messages on meeting pages

[#10256](https://github.com/macro-inc/macro/pull/10256), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

Call chat on quick and scheduled meeting pages crashed when a signed-in viewer saw the first message. These pages do not mount the app's notification state.

## Fix

- Skip message notification read-marking when the notification source is absent.
- Add a desktop and phone browser regression for a guest message in call chat.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Call/chat/browser-test/call-chat.browser.e2e.ts`
- `apps/web/src/features/channel/Call/chat/browser-test/call-chat.tsx`
- `apps/web/src/features/channel/Channel/tests/create-channel-unread-navigation.test.tsx`
- `apps/web/src/features/notifications/tests/mark-message-notifications.test.tsx`

## Prior art

_not recorded_
