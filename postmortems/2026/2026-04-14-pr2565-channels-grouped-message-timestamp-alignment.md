---
pr: 2565
title: "fix[channels]: grouped message timestamp alignment"
date: 2026-04-14
area: "unknown"
crates: []
paths:
  - "js/app/packages/channel/Message/ChannelMessage.tsx"
severity: user-facing
source: enriched
---

# fix[channels]: grouped message timestamp alignment

[#2565](https://github.com/macro-inc/macro/pull/2565), merged 2026-04-14.

## Symptom

Timestamps could align incorrectly on grouped channel messages.

## Root cause

`GroupedMessageLayout` assigned its flex sizing directly to `MessageContentSlot` instead of a stable wrapper.

## Fix

`ChannelMessage.tsx` wraps the slot in a `div` with `flex-1 min-w-0`. This gives the grouped row a flexible content column next to its timestamp.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2539](https://github.com/macro-inc/macro/pull/2539): Earlier fix for grouped message timestamp alignment.
