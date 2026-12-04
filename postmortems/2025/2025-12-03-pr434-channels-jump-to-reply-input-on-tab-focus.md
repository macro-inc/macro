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
source: backfilled
---

# fix[channels]: jump to reply input on tab focus

[#434](https://github.com/macro-inc/macro/pull/434), merged 2025-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The reply input portaller had some logic that if a thread reply portal mount changed, we should refocus that reply input. This allows a thread reply input to stay focused as it gets moved around the DOM as other thread messages come in.

However, when we refetched channel data on browser tab focus, this effect was running. Now the effect checks if a thread reply input was the previously focused element before focusing it.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
