---
pr: 721
title: "fix(channel): Sending, editing, and deleting a message not updating view"
date: 2025-12-18
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/BaseInput.tsx"
  - "js/app/packages/block-channel/component/Block.tsx"
  - "js/app/packages/block-channel/component/Channel.tsx"
  - "js/app/packages/block-channel/component/ChannelInput.tsx"
  - "js/app/packages/block-channel/component/Message/MessageContainer.tsx"
  - "js/app/packages/block-channel/component/Message/actions.ts"
  - "js/app/packages/block-channel/component/ReplyInputsPortaler.tsx"
  - "js/app/packages/block-channel/signal/channel.ts"
  - "js/app/packages/queries/channel/message.ts"
severity: user-facing
source: backfilled
---

# fix(channel): Sending, editing, and deleting a message not updating view

[#721](https://github.com/macro-inc/macro/pull/721), merged 2025-12-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Also fixes an issue with scroll jumping caused by Suspense after invalidation when replying to a message

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
