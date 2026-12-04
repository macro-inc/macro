---
pr: 434
title: "fix[channels]: jump to reply input on tab focus"
date: 2025-12-03
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-channel/component/BaseInput.tsx"
  - "js/app/packages/block-channel/component/ReplyInputsPortaler.tsx"
severity: user-facing
source: enriched
---

# fix[channels]: jump to reply input on tab focus

[#434](https://github.com/macro-inc/macro/pull/434), merged 2025-12-03.

## Symptom

Returning to a channel's browser tab could move focus to a thread reply input.

## Root cause

The portal effect in `ReplyInputsPortaler` restored reply input focus when its mount
target changed, including during the refetch on tab focus.

## Fix

`js/app/packages/block-channel/component/BaseInput.tsx` reports focus and blur to the
reply portaler. `ReplyInputsPortaler.tsx` tracks the focused thread with a short delay
before clearing it on blur, and only restores focus for that thread.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#41](https://github.com/macro-inc/macro/pull/41): Also addresses focus behavior in channel reply inputs.
