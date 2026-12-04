---
pr: 825
title: "fix(channel): channel not auto updating messages"
date: 2026-01-07
area: "channel"
crates: []
paths:
  - "js/app/packages/queries/channel/channel.ts"
severity: user-facing
source: backfilled
---

# fix(channel): channel not auto updating messages

[#825](https://github.com/macro-inc/macro/pull/825), merged 2026-01-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Added a `staleTime` of 0 for the `channelQueryOptions` so that we always fetch the latest data when the block is mounted

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
