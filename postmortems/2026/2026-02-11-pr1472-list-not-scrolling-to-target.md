---
pr: 1472
title: "fix(channel): list not scrolling to target"
date: 2026-02-11
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: enriched
---

# fix(channel): list not scrolling to target

[#1472](https://github.com/macro-inc/macro/pull/1472), merged 2026-02-11.

## Symptom

The channel list could fail to scroll to the requested message.

## Root cause

The target offset calculations in `MessageList.tsx` assumed scroll offsets grew from the visual top, but the reversed list measures from the bottom.

## Fix

Translate the target's visual bounds into bottom-origin offsets. Recompute start, end, center, and nearest alignment in that coordinate system.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#527](https://github.com/macro-inc/macro/pull/527): Earlier fix for moving to a target channel message from Soup.
