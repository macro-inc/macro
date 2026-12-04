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
source: backfilled
---

# fix(new-channels): better thread scrolling + fix data-channel-nav highlight-nav highlight issue

[#2100](https://github.com/macro-inc/macro/pull/2100), merged 2026-03-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Better channel thread scroll handling. Waits for replies to mount before attempting to scroll
- Fixes issue with mouse modality hiding go to message highlight results

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
