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
source: enriched
---

# fix(channel): notifications not being marked as read

[#1101](https://github.com/macro-inc/macro/pull/1101), merged 2026-01-20.

## Symptom

A channel could keep unread notifications while its split was active or after the user focused it.

## Root cause

`Channel` lacked mark-as-read triggers for incoming notifications on an active split and for split activation with unread notifications.

## Fix

`Channel.tsx` listens for incoming notifications matching the active channel and for activation with unread notifications. Both paths use `makeDebouncedChannelNotificationReadMarker` to batch the mark-as-read calls.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
