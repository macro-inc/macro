---
pr: 2660
title: "fix(channels): sometimes channels don't load any messages"
date: 2026-04-17
area: "channels"
crates: []
paths:
  - "js/app/packages/channel/Channel/create-target-message-controller.ts"
severity: user-facing
source: enriched
---

# fix(channels): sometimes channels don't load any messages

[#2660](https://github.com/macro-inc/macro/pull/2660), merged 2026-04-17.

## Symptom

Opening a channel sometimes loaded no messages.

## Root cause

The restored-cache check in `create-target-message-controller.ts` relied on the first page's previous cursor and could miss a stale page parameter left by pagination.

## Fix

In `clearStaleRestoredChannelData`, treat either a previous cursor or a non-null first page parameter as stale. Clear that restored cache so the channel can load from the latest page.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2447](https://github.com/macro-inc/macro/pull/2447): Earlier fix for the channel's initial scroll race.
