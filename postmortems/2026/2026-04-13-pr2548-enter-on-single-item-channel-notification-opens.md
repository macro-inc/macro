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
source: enriched
---

# fix(inbox): Enter on single-item channel notification opens that message

[#2548](https://github.com/macro-inc/macro/pull/2548), merged 2026-04-13.

## Symptom

Pressing Enter on an inbox channel with a single notification stack opened the channel without targeting the message.

## Root cause

The Soup hotkey path used generic entity navigation and did not inspect the channel's notification stacks.

## Fix

The Enter and Shift+Enter handlers in `use-soup-view-hotkeys.ts` first try `openSingleStackNotification`. The helper opens the most recent notification in the single stack and passes the requested split behavior.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#911](https://github.com/macro-inc/macro/pull/911): Fixed navigation to channel message and thread targets from notifications.
