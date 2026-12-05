---
pr: 2101
title: "fix(new-channels): prevent enter reply hotkey from triggering while editing"
date: 2026-03-22
area: "new-channels"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/channel/Channel/create-channel-hotkeys.ts"
  - "js/app/packages/channel/Thread/ChannelThread.tsx"
  - "js/app/packages/channel/Thread/create-thread-hotkeys.ts"
severity: user-facing
source: enriched
---

# fix(new-channels): prevent enter reply hotkey from triggering while editing

[#2101](https://github.com/macro-inc/macro/pull/2101), merged 2026-03-22.

## Symptom

Pressing Enter while editing a selected channel message could trigger the reply hotkey.

## Root cause

The selection hotkeys used selection and ownership conditions without checking whether the message editor was active.

## Fix

`Channel.tsx` passes editor state to `create-channel-hotkeys.ts`, and the thread components apply the corresponding condition. The reply and edit checks require no active edit, and editing still requires ownership.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
