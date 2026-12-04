---
pr: 9123
title: "fix(channels): pass support-channel visibility to the team channels list"
date: 2026-10-29
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/core/support-channels.ts"
  - "apps/web/src/features/channels-view/queries.ts"
severity: user-facing
source: backfilled
---

# fix(channels): pass support-channel visibility to the team channels list

[#9123](https://github.com/macro-inc/macro/pull/9123), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Opening Chat crashes with `a is not a function`. The team channels section (#8041) and support-channel hiding (#9097) merged independently: #9097 made the visibility accessor a required argument of `useChannelsDataSource`, and the `team_channels` source from #8041 doesn't pass it, so the items memo calls `undefined`.

## Fix

- Pass `hideSupportChannels` to the `team_channels` source.
- Accept `team_channels` as a scope in `applySupportChannelVisibility`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
