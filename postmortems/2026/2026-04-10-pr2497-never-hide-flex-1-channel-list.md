---
pr: 2497
title: "fix(channel): never hide flex-1 channel list"
date: 2026-04-10
area: "channel"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
severity: user-facing
source: enriched
---

# fix(channel): never hide flex-1 channel list

[#2497](https://github.com/macro-inc/macro/pull/2497), merged 2026-04-10.

## Symptom

The channel message-list container was absent when the channel had no messages.

## Root cause

In `channel/Channel/Channel.tsx`, the message count guard wrapped the flex container and its refs.

## Fix

Move the conditional inside the flex container. Keep the container mounted and render only its message content conditionally.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
