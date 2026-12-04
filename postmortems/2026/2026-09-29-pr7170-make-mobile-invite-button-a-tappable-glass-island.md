---
pr: 7170
title: "fix(channels): make mobile Invite button a tappable glass island"
date: 2026-09-29
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/channel/channel-invite-button.tsx"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): make mobile Invite button a tappable glass island

[#7170](https://github.com/macro-inc/macro/pull/7170), merged 2026-09-29.

## Symptom

The invite button in the mobile channel header appeared but did not respond to taps.

## Root cause

`ChannelInviteButton` was portaled into a touch header with pointer events disabled, without a `HeaderIsland` to re-enable them.

## Fix

Wrap the invite button in a `HeaderIsland` in `NewChannelBlockAdapter.tsx`. Use the touch-specific button style and hide the wrapper if there is no invite button.

## How it was found

A user reported that the new mobile header button was not clickable.

## Prevention

No new regression test added.

## Prior art

- [#7005](https://github.com/macro-inc/macro/pull/7005): introduced the invite button without the touch header wrapper.
