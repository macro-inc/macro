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
source: enriched
---

# fix(calls): show call chat messages on meeting pages

[#10256](https://github.com/macro-inc/macro/pull/10256), merged 2026-11-10.

## Symptom

A guest's first message could crash call chat for a signed-in viewer on a quick or scheduled meeting page.

## Root cause

`MarkMessageNotifications` assumed the app-wide notification provider existed even on standalone meeting pages.

## Fix

Make the notification source optional on this path and skip read-marking when it is unavailable. Message rendering can proceed without the provider.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Call/chat/browser-test/call-chat.browser.e2e.ts` checks guest message rendering on phone and desktop. The read-marker tests cover the absent source.

## Prior art

None found.
