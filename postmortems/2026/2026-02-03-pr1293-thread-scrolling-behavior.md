---
pr: 1293
title: "fix: thread scrolling behavior"
date: 2026-02-03
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/Message/MessageContainer.tsx"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: enriched
---

# fix: thread scrolling behavior

[#1293](https://github.com/macro-inc/macro/pull/1293), merged 2026-02-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Use nearest alignment for the thread scroll in `MessageContainer.tsx`. Scroll directly to offset zero in `MessageList.tsx` to reach the bottom of the reversed list.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#691](https://github.com/macro-inc/macro/pull/691): It addressed scroll position jumps in the channel message list.
