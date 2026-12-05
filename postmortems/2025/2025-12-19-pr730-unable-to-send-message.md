---
pr: 730
title: "fix(channel): Unable to send message"
date: 2025-12-19
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/ChannelInput.tsx"
  - "js/app/packages/block-channel/component/ReplyInputsPortaler.tsx"
  - "js/app/packages/block-channel/signal/channel.ts"
severity: user-facing
source: enriched
---

# fix(channel): Unable to send message

[#730](https://github.com/macro-inc/macro/pull/730), merged 2025-12-19.

## Symptom

Sending a channel message or thread reply failed with a block store access error.

## Root cause

`useSendChannelMessageAction` in `channel.ts` read the channel ID from `channelStore.get.id` when sending.

## Fix

Have `ChannelInput.tsx` and `ReplyInputsPortaler.tsx` pass channel ID accessors into the action. The action now takes the destination from the active input.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
