---
pr: 186
title: "fix: arrow keys in channel work to navigate messages"
date: 2025-11-17
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/Channel.tsx"
  - "js/app/packages/block-channel/component/Message/MessageContainer.tsx"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: enriched
---

# fix: arrow keys in channel work to navigate messages

[#186](https://github.com/macro-inc/macro/pull/186), merged 2025-11-17.

## Symptom

Arrow keys inside a channel moved through the surrounding list instead of navigating messages.

## Root cause

`Channel.tsx` focused the channel wrapper when opened via list shortcuts, and its backward-navigation handler returned early when the wrapper held focus.

## Fix

Pass the last message body ref from `MessageContainer.tsx` through `MessageList.tsx` to `Channel.tsx`. Wait for the message to enter the DOM before focusing it, and let channel navigation handle arrow keys while freeing the letter shortcuts.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
