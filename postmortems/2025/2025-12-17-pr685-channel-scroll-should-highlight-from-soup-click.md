---
pr: 685
title: "fix(channels): channel scroll should highlight from soup click + not highlight unwanted target message on message send"
date: 2025-12-17
area: "channels"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListView.tsx"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: backfilled
---

# fix(channels): channel scroll should highlight from soup click + not highlight unwanted target message on message send

[#685](https://github.com/macro-inc/macro/pull/685), merged 2025-12-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

i introduced a bug where if you had an active target and then added a new message it would re-flash the target. also you wouldn't be able to re-highlight a target from soup if you had the channel open in a separate split. this fixes both of these. there's still some wonkiness around the channel fetch invalidation causing some full re-layouts when you respond in a thread (the attached video shows some of this jankiness) but that's a separate issue to this

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
