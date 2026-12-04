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
source: backfilled
---

# fix(channel): file drop overlay issues

[#1042](https://github.com/macro-inc/macro/pull/1042), merged 2026-01-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR changes the overlay display logic to only display the overlay when dragging over the input OR when dragging over the channel and input is not a reply input. Also, adds a `dragend` event listener to the `fileDrop` directive to avoid possible edge case where the onDragEnd is not called

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
