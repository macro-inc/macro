---
pr: 1302
title: "fix(channels): fix optimistically insert attachments"
date: 2026-02-03
area: "channels"
crates: []
paths:
  - "js/app/packages/block-channel/component/BaseInput.tsx"
  - "js/app/packages/block-channel/component/ChannelInput.tsx"
  - "js/app/packages/block-channel/component/ReplyInputsPortaler.tsx"
  - "js/app/packages/block-channel/hooks/message.tsx"
  - "js/app/packages/block-channel/signal/channel.ts"
  - "js/app/packages/queries/channel/message.ts"
severity: user-facing
source: enriched
---

# fix(channels): fix optimistically insert attachments

[#1302](https://github.com/macro-inc/macro/pull/1302), merged 2026-02-03.

## Symptom

Newly sent channel messages could appear immediately without their attachments.

## Root cause

`optimisticInsertChannelMessage` in `js/app/packages/queries/channel/message.ts` inserted the message into the cache without inserting its attachments.

## Fix

The optimistic mutation inserts attachment rows tied to the temporary message ID. Rollback removes those rows and successful replacement rewrites them to the real message ID. Both channel composers use `useSendChannelMessage` from `hooks/message.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#721](https://github.com/macro-inc/macro/pull/721): Earlier fix for channel message mutations failing to update the displayed list.
