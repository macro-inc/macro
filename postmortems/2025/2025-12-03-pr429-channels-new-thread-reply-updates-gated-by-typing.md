---
pr: 429
title: "fix[channels]: new thread reply updates gated by typing"
date: 2025-12-03
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-channel/component/BaseInput.tsx"
  - "js/app/packages/block-channel/component/ChannelInput.tsx"
  - "js/app/packages/block-channel/component/DraftChannelInput.tsx"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
  - "js/app/packages/block-channel/component/ReplyInputsPortaler.tsx"
severity: user-facing
source: backfilled
---

# fix[channels]: new thread reply updates gated by typing

[#429](https://github.com/macro-inc/macro/pull/429), merged 2025-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

We portal the thread reply input into the correct location, so that it can stay in the correct position as thread replies come in. However, if a user is typing as this re-portaling happens, the user can lose input. To correct this, we do not update new message in threads until the user momentarily stops typing. 

This logic had been in place before, but now it is actually working correctly, and on a per-thread basis.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
