---
pr: 1042
title: "fix(channel): file drop overlay issues"
date: 2026-01-15
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/BaseInput.tsx"
  - "js/app/packages/core/directive/fileDrop.ts"
severity: user-facing
source: enriched
---

# fix(channel): file drop overlay issues

[#1042](https://github.com/macro-inc/macro/pull/1042), merged 2026-01-15.

## Symptom

Dragging a file over the channel could show a drop overlay on a reply composer outside the pointer's target.

## Root cause

`BaseInput` treated the channel-wide drag flag as sufficient for any input, and `fileDrop` did not handle `dragend` directly.

## Fix

`BaseInput.tsx` limits channel-wide overlays to the main composer and shows a reply overlay only for a drag over that input. `fileDrop.ts` resets its drag counter and calls `onDragEnd` when the element receives `dragend`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
