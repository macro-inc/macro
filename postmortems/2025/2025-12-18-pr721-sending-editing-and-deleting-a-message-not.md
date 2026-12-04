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
source: enriched
---

# fix(channel): Sending, editing, and deleting a message not updating view

[#721](https://github.com/macro-inc/macro/pull/721), merged 2025-12-18.

## Symptom

Sending, editing, or deleting channel messages did not update the UI as expected. Replying could also make the channel scroll position jump.

## Root cause

The message actions in the composers and message controls used the previous `signal/channel.ts` helpers. Reply invalidation triggered Suspense and shifted the channel UI.

## Fix

Move the composers to `useSendChannelMessageAction` and the edit and delete controls to query mutations. Retain previous channel data as a placeholder in `Block.tsx` and give `ChannelInput` a separate Suspense boundary in `Channel.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#618](https://github.com/macro-inc/macro/pull/618): It addressed reactive updates to the channel query after a mutation.
