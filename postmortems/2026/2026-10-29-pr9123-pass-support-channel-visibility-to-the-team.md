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
source: enriched
---

# fix(channels): pass support-channel visibility to the team channels list

[#9123](https://github.com/macro-inc/macro/pull/9123), merged 2026-10-29.

## Symptom

Opening Chat could crash with a function-call error.

## Root cause

The team channel source omitted `hideSupportChannels` after `useChannelsDataSource` made it required. The items memo then attempted to call an undefined accessor.

## Fix

Pass the visibility accessor from `queries.ts` and accept the team-channel scope in `support-channels.ts`. This applies the support-channel visibility rule to the new list.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#8041](https://github.com/macro-inc/macro/pull/8041): Added the independent team channels source.
- [#9097](https://github.com/macro-inc/macro/pull/9097): Made the support-channel visibility accessor required.
