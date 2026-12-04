---
pr: 2548
title: "fix(inbox): Enter on single-item channel notification opens that message"
date: 2026-04-13
area: "inbox"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "js/app/packages/notifications/index.ts"
  - "js/app/packages/notifications/notification-navigation.ts"
severity: user-facing
source: backfilled
---

# fix(inbox): Enter on single-item channel notification opens that message

[#2548](https://github.com/macro-inc/macro/pull/2548), merged 2026-04-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- When a channel entity in the inbox has exactly one notification stack, Enter now opens that specific notification (navigating to the message) instead of just opening the channel
- Shift+Enter also handles this case, opening the notification in a new split
- Extracted `openSingleStackNotification` helper in `notification-navigation.ts` to encapsulate the stack check + open logic

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
