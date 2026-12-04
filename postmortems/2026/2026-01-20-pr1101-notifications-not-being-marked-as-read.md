---
pr: 1101
title: "fix(channel): notifications not being marked as read"
date: 2026-01-20
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/Channel.tsx"
  - "js/app/packages/notifications/components/DebouncedNotificationReadMarker.tsx"
  - "js/app/packages/notifications/index.ts"
severity: user-facing
source: backfilled
---

# fix(channel): notifications not being marked as read

[#1101](https://github.com/macro-inc/macro/pull/1101), merged 2026-01-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Adds `makeDebouncedMarker` and `makeDebouncedChannelNotificationReadMarker` primitives
- Adds effect to listen for panel active state change to mark notifications as read
- Adds effect to listen to incoming notifications for channel and marks them as read

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
