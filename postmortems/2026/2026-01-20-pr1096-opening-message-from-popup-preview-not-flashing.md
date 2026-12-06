---
pr: 1096
title: "fix(channel): Opening message from popup preview not flashing message"
date: 2026-01-20
area: "channel"
crates: []
paths:
  - "js/app/packages/app/component/soupContextHelpers.ts"
  - "js/app/packages/block-channel/component/Block.tsx"
severity: user-facing
source: enriched
---

# fix(channel): Opening message from popup preview not flashing message

[#1096](https://github.com/macro-inc/macro/pull/1096), merged 2026-01-20.

## Symptom

Opening a channel message from a popup preview did not flash the target message.

## Root cause

`openEntityInSplitFromUnifiedList` sent a nested `target` object instead of using the channel's message and thread parameter keys.

## Fix

`soupContextHelpers.ts` sends the target through `CHANNEL_PARAMS`. `Block.tsx` reads the matching URL parameters and builds the `TargetMessageInfo` passed to the message list.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
