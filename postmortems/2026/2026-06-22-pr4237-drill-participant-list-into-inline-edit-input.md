---
pr: 4237
title: "fix(channel): drill participant list into inline edit input"
date: 2026-06-22
area: "channel"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/channel/Channel/InlineMessageEditor.tsx"
  - "js/app/packages/channel/Message/ChannelMessage.tsx"
  - "js/app/packages/channel/Thread/ChannelThread.tsx"
  - "js/app/packages/channel/Thread/ThreadReplyList.tsx"
  - "js/app/packages/channel/Thread/types.ts"
severity: user-facing
source: enriched
---

# fix(channel): drill participant list into inline edit input

[#4237](https://github.com/macro-inc/macro/pull/4237), merged 2026-06-22.

## Symptom

The inline channel message and thread reply editors lacked the channel participant list.

## Root cause

The channel and thread components did not pass the participant accessor down to `MessageEditorContent` in `InlineMessageEditor.tsx`.

## Fix

Thread the participant accessor through `ChannelMessage`, `ChannelThread`, and `ThreadReplyList`. Forward it to the inline input when editing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
