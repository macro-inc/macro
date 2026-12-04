---
pr: 2539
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

[#2539](https://github.com/macro-inc/macro/pull/2539), merged 2026-04-14.

## Symptom

The timestamp on grouped channel messages was misaligned.

## Root cause

The timestamp and grouped message content in `GroupedMessageLayout` used separate layout containers.

## Fix

`ChannelMessage.tsx` puts the grouped timestamp and content in a shared, top-aligned flex row. The row retains the spacing between the timestamp and message.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1955](https://github.com/macro-inc/macro/pull/1955): Earlier channel message alignment fix in the same component.
