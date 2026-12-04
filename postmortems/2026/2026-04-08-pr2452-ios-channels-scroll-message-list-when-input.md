---
pr: 2452
title: "fix[ios channels]: scroll message list when input focused\""
date: 2026-04-08
area: "unknown"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/channel/Channel/ThreadList.tsx"
  - "js/app/packages/channel/Channel/constants.ts"
  - "js/app/packages/channel/Channel/create-main-input-keyboard-handler.ts"
severity: user-facing
source: enriched
---

# fix[ios channels]: scroll message list when input focused"

[#2452](https://github.com/macro-inc/macro/pull/2452), merged 2026-04-08.

## Symptom

On native iOS, focusing the main channel input left the message list above the bottom even if it had been near the bottom before focus.

## Root cause

`Channel.tsx` had no main-input focus handler to restore the list position for this case.

## Fix

Wire the input ref into `createMainInputKeyboardHandler`, which scrolls the message list to the bottom when it was already near it. Share `NEAR_BOTTOM_THRESHOLD` with `ThreadList.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
