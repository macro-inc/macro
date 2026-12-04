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
source: enriched
---

# fix(channel): scroll position jumping and flickering

[#691](https://github.com/macro-inc/macro/pull/691), merged 2025-12-18.

## Symptom

The channel message list flickered and jumped during scrolling.

## Root cause

In `block-channel/component/MessageList/MessageList.tsx`, the forward-rendered virtual list used reactive effects to adjust scroll position.

## Fix

Render messages in reverse order and remove scroll-correction effects in `MessageList.tsx`. Update `CustomScrollbar.tsx` for reverse scroll calculations and centralize thread state and scroll calls in `MessageListContentContext`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#156](https://github.com/macro-inc/macro/pull/156): Earlier fix for channel scrolling in the same message list.
