---
pr: 2456
title: "fix(channels): fix suspense boundry for thread replies"
date: 2026-04-08
area: "channels"
crates: []
paths:
  - "js/app/packages/channel/Thread/ChannelThread.tsx"
severity: user-facing
source: enriched
---

# fix(channels): fix suspense boundry for thread replies

[#2456](https://github.com/macro-inc/macro/pull/2456), merged 2026-04-08.

## Symptom

_not recorded_

## Root cause

`ChannelThread.tsx` rendered `Thread.ReplyList` without a boundary local to the reply list.

## Fix

`ChannelThread.tsx` wraps `Thread.ReplyList` in `DebugSuspense`. Suspension in the reply list is handled inside the thread.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2110](https://github.com/macro-inc/macro/pull/2110): Earlier work on stabilizing channel thread rendering while fetching replies.
