---
pr: 3168
title: "fix(call): remove join_call from history to prevent going back into the call"
date: 2026-05-11
area: "call"
crates: []
paths:
  - "js/app/packages/block-channel/component/NewChannelBlockAdapter.tsx"
severity: user-facing
source: enriched
---

# fix(call): remove join_call from history to prevent going back into the call

[#3168](https://github.com/macro-inc/macro/pull/3168), merged 2026-05-11.

## Symptom

Reloading after leaving a call could replay the join link. Clearing it before a join completed could also remove the link needed to retry.

## Root cause

`NewChannelBlockAdapter` tried to clear the `joinCall` query parameter at adapter mount instead of observing the active call state.

## Fix

Use a computation in `NewChannelBlockAdapter.tsx` to wait until the user is in the call for this channel. Replace the URL at that point to remove the join parameter.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
