---
pr: 2236
title: "fix(channels): various bugs"
date: 2026-03-27
area: "channels"
crates: []
paths:
  - "js/app/packages/app/lib/analytics/posthog.tsx"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: enriched
---

# fix(channels): various bugs

[#2236](https://github.com/macro-inc/macro/pull/2236), merged 2026-03-27.

## Symptom

Jumping to a channel message could flicker, and the New messages button could remain visible after those messages were viewed.

## Root cause

`MessageList.tsx` used scroll direction and unviewed-message calculations that produced incorrect state. `useFeatureFlag` also returned a fresh object on refresh even when the enabled value and payload were unchanged.

## Fix

`MessageList.tsx` revises scroll and unviewed-message tracking and removes shift and prepend handling. The feature-flag memo compares the enabled value and payload before notifying dependents.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#156](https://github.com/macro-inc/macro/pull/156): Addressed earlier channel scroll behavior.
- [#533](https://github.com/macro-inc/macro/pull/533): Addressed message-list scroll jumps.
