---
pr: 2586
title: "fix(call): noise filtering"
date: 2026-04-15
area: "call"
crates: []
paths:
  - "js/app/packages/channel/Call/CallContext.tsx"
severity: user-facing
source: enriched
---

# fix(call): noise filtering

[#2586](https://github.com/macro-inc/macro/pull/2586), merged 2026-04-15.

## Symptom

The microphone noise filter could be attached without suppressing noise.

## Root cause

`createCallState` in `CallContext.tsx` attached the noise processor without enabling it explicitly.

## Fix

The call setup requests the high-quality filter setting and calls `setEnabled(true)` after attaching it. This activates filtering on the microphone track.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2553](https://github.com/macro-inc/macro/pull/2553): previously fixed noise suppression when microphone selection changes.
