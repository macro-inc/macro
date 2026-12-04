---
pr: 691
title: "fix(channel): scroll position jumping and flickering"
date: 2025-12-18
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/Message/MessageContainer.tsx"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
  - "js/app/packages/block-channel/component/ReplyInputsPortaler.tsx"
  - "js/app/packages/core/component/CustomScrollbar.tsx"
  - "js/app/patches/virtua%400.48.1.patch"
severity: user-facing
source: backfilled
---

# fix(channel): scroll position jumping and flickering

[#691](https://github.com/macro-inc/macro/pull/691), merged 2025-12-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR:
- Updates channel `MessageList` to render messages in reverse order to solve issues with scroll position jumping and flickering
- Removes some `createEffect` usage that was used to update scroll position
- Adds a `reverse` prop to `CustomScrollbar` and updates calculations to handle the reverse direction
- Updates `CustomScrollbar` to handle label visibility rather than being provided it by the user
- Adds `MessageListContentContext` for managing thread state and handling scroll calls
- Updates `MessageList` and `ReplyInputsPortaler` to no longer take in `threadViewStore` and `virtualHandle` props
- Cleans up some unused props as well

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
