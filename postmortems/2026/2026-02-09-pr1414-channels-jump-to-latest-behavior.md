---
pr: 1414
title: "fix[channels]: Jump to Latest behavior"
date: 2026-02-09
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: enriched
---

# fix[channels]: Jump to Latest behavior

[#1414](https://github.com/macro-inc/macro/pull/1414), merged 2026-02-09.

## Symptom

The channel's Jump to Latest control could appear while scrolling up to read older messages.

## Root cause

`MessageListImpl` in `MessageList.tsx` used `!isNearBottom()` as its scroll condition, without checking direction.

## Fix

`MessageListImpl` requires an offset over 2,000 pixels and at least 100 pixels of cumulative downward scrolling. Upward scrolling resets the directional state immediately.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
