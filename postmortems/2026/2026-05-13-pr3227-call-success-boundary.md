---
pr: 3227
title: "fix(call): call success boundary"
date: 2026-05-13
area: "call"
crates: []
paths:
  - "js/app/packages/channel/Call/CallContext.tsx"
severity: user-facing
source: enriched
---

# fix(call): call success boundary

[#3227](https://github.com/macro-inc/macro/pull/3227), merged 2026-05-13.

## Symptom

A user could enter a call and then be kicked out when join timed out.

## Root cause

`createCallState` in `CallContext.tsx` awaited microphone and device setup after the room connection succeeded. Slow device setup could trigger failed-join cleanup for the connected room.

## Fix

The join returns after the room connects and runs `finishLocalMediaSetup` in the background. The setup checks that the target room is still current before changing local media.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
