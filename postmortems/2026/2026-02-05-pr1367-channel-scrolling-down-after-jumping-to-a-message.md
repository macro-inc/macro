---
pr: 1367
title: "fix(channel): channel scrolling down after jumping to a message"
date: 2026-02-05
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: enriched
---

# fix(channel): channel scrolling down after jumping to a message

[#1367](https://github.com/macro-inc/macro/pull/1367), merged 2026-02-05.

## Symptom

After jumping to a channel message, the list could scroll back down.

## Root cause

The `threadRows` memo in `MessageListImpl` recreated every row object whenever it recomputed.

## Fix

Use `mapArray` over the reversed message list in `MessageList.tsx`. This reuses mapped rows for unchanged message entries while preserving the display order.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#533](https://github.com/macro-inc/macro/pull/533): Earlier fix for scroll jumps in the channel and email lists.
