---
pr: 2100
title: "fix(new-channels): better thread scrolling + fix data-channel-nav highlight-nav highlight issue"
date: 2026-03-22
area: "new-channels"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/channel/Channel/ThreadList.tsx"
  - "js/app/packages/channel/Channel/create-target-message-controller.ts"
  - "js/app/packages/channel/Channel/util.ts"
  - "js/app/packages/channel/Thread/ChannelThread.tsx"
  - "js/app/packages/channel/Thread/ThreadReplyList.tsx"
  - "js/app/packages/channel/Thread/types.ts"
severity: user-facing
source: enriched
---

# fix(new-channels): better thread scrolling + fix data-channel-nav highlight-nav highlight issue

[#2100](https://github.com/macro-inc/macro/pull/2100), merged 2026-03-22.

## Symptom

Navigating to a channel thread reply could miss its scroll target. Go-to-message highlighting could also be hidden in mouse modality.

## Root cause

Reply scrolling could run before the replies mounted, and `Channel.tsx` forwarded navigation without resetting input modality.

## Fix

Track a pending reply scroll separately from the highlighted reply in the target message controller. Clear the pending scroll after the thread reports completion, and reset keyboard modality when invoking go-to-message.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
