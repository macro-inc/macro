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
source: enriched
---

# fix[channels]: new thread reply updates gated by typing

[#429](https://github.com/macro-inc/macro/pull/429), merged 2025-12-03.

## Symptom

A new reply could interrupt typing and cause a draft reply to lose input.

## Root cause

The reply editor is portaled into the message list. `MessageList.tsx` read live thread data when building the list, and the shared typing flag could clear when another user's reply arrived.

## Fix

The list builds rows from a separate `viewThreads` store and defers updates for the thread with the active draft until typing pauses. `ReplyInputsPortaler.tsx` reports which thread is being edited, so other threads can keep updating.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
