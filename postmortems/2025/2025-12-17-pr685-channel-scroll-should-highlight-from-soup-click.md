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
source: enriched
---

# fix(channels): channel scroll should highlight from soup click + not highlight unwanted target message on message send

[#685](https://github.com/macro-inc/macro/pull/685), merged 2025-12-17.

## Symptom

A new channel message could flash the previous target again. Clicking the same Soup result also failed to flash its target in a channel that was already open in another split.

## Root cause

`MessageList.tsx` mixed list updates with target-driven scrolling. `UnifiedListView.tsx` relied exclusively on block parameters to deliver the target to the destination channel.

## Fix

`UnifiedListView.tsx` also sends the target through `goToLocationFromParams` on the channel handle. `MessageList.tsx` updates its scroll effects so message-list changes do not replay the existing highlight.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#644](https://github.com/macro-inc/macro/pull/644): Earlier change to scrolling from Soup into a channel.
- [#669](https://github.com/macro-inc/macro/pull/669): Earlier change to channel opening and the stability of its target location.
