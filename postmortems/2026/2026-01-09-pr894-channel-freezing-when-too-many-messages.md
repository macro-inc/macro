---
pr: 894
title: "fix(channel): channel freezing when too many messages"
date: 2026-01-09
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: backfilled
---

# fix(channel): channel freezing when too many messages

[#894](https://github.com/macro-inc/macro/pull/894), merged 2026-01-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This was caused by `virtua` miscalculating the range because of a large amount of elements having an initial size of 0. Adding a default `itemSize` should resolve the issue so that `virtua` does not have to wait to auto measure the sizes of the elements

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
