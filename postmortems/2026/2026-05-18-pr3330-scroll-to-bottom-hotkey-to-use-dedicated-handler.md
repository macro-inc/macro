---
pr: 3330
title: "fix(channels): scroll-to-bottom hotkey to use dedicated handler"
date: 2026-05-18
area: "channels"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/channel/Channel/create-channel-hotkeys.ts"
severity: user-facing
source: enriched
---

# fix(channels): scroll-to-bottom hotkey to use dedicated handler

[#3330](https://github.com/macro-inc/macro/pull/3330), merged 2026-05-18.

## Symptom

The Go to latest message hotkey could stop short of the latest messages when the current query was anchored earlier in a channel.

## Root cause

`create-channel-hotkeys.ts` selected the previous loaded message and scrolled to it, bypassing the channel's bottom-navigation handler.

## Fix

The hotkey calls `handleScrollToBottom` in `Channel.tsx`. The shared handler resets targeted pagination when needed and otherwise scrolls the current list to its end.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
