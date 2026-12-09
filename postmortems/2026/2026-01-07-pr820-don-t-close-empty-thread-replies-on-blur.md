---
pr: 820
title: "fix: don't close empty thread replies on blur"
date: 2026-01-07
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/BaseInput.tsx"
  - "js/app/packages/block-channel/component/ChannelInput.tsx"
  - "js/app/packages/block-channel/component/DraftChannelInput.tsx"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
  - "js/app/packages/block-channel/component/ReplyInputsPortaler.tsx"
severity: user-facing
source: enriched
---

# fix: don't close empty thread replies on blur

[#820](https://github.com/macro-inc/macro/pull/820), merged 2026-01-07.

## Symptom

An empty channel thread reply composer closed when it lost focus.

## Root cause

`BaseInput` called `onEmptyBlur` from its blur handler when the Markdown was blank. `ReplyInputsPortaler` used that callback to close the thread reply.

## Fix

`js/app/packages/block-channel/component/BaseInput.tsx` removes draft closing from the blur handler and renames the callback to `closeDraft`. `ReplyInputsPortaler.tsx` and `MessageList.tsx` use explicit draft and thread-reply closing names for the remaining actions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
