---
pr: 4684
title: "fix(channels): untarget message on click"
date: 2026-07-09
area: "channels"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/channel/Thread/ChannelThread.tsx"
  - "js/app/packages/channel/Thread/types.ts"
severity: user-facing
source: enriched
---

# fix(channels): untarget message on click

[#4684](https://github.com/macro-inc/macro/pull/4684), merged 2026-07-09.

## Symptom

Clicking the targeted root message in a channel thread left its navigation target active.

## Root cause

In `ChannelThread.tsx`, root clicks had no callback to release a navigation target for the thread itself.

## Fix

Detect a root target from the thread ID and absence of a targeted reply. Call the new `onClearTarget` callback on click and wire it to `releaseSelectionAndTarget` in `Channel.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2100](https://github.com/macro-inc/macro/pull/2100): Earlier change to channel thread navigation highlights.
