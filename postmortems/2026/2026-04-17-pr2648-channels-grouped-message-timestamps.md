---
pr: 2648
title: "fix[channels]: grouped message timestamps"
date: 2026-04-17
area: "unknown"
crates: []
paths:
  - "js/app/packages/channel/Message/ChannelMessage.tsx"
  - "js/app/packages/channel/Message/HoverActions.tsx"
  - "js/app/packages/channel/Message/Layout.tsx"
  - "js/app/packages/channel/Message/Timestamp.tsx"
  - "js/app/packages/core/util/date.ts"
severity: user-facing
source: enriched
---

# fix[channels]: grouped message timestamps

[#2648](https://github.com/macro-inc/macro/pull/2648), merged 2026-04-17.

## Symptom

Grouped channel messages displayed their compact timestamps inline.

## Root cause

`GroupedMeta` placed `Message.Timestamp` in its normal flex row, and the regular layout had no hover positioning for its timestamp.

## Fix

Move the grouped timestamp into an absolute hover container and render it in time-only format. The regular layout shows date and time and repositions the timestamp above hover actions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2539](https://github.com/macro-inc/macro/pull/2539): Adjusted grouped channel message timestamp alignment.
