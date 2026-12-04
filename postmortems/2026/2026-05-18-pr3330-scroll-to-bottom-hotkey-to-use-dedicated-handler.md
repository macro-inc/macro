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
source: backfilled
---

# fix(channels): scroll-to-bottom hotkey to use dedicated handler

[#3330](https://github.com/macro-inc/macro/pull/3330), merged 2026-05-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Refactored the "go to latest message" hotkey implementation to use a dedicated `handleScrollToBottom` callback instead of inline logic, improving code organization and reusability.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
