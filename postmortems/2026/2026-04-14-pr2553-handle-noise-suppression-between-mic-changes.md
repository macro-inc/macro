---
pr: 2553
title: "fix(call): handle noise suppression between mic changes"
date: 2026-04-14
area: "call"
crates: []
paths:
  - "js/app/packages/channel/Call/CallContext.tsx"
severity: user-facing
source: enriched
---

# fix(call): handle noise suppression between mic changes

[#2553](https://github.com/macro-inc/macro/pull/2553), merged 2026-04-14.

## Symptom

Noise suppression could stop working after switching microphones during a call.

## Root cause

`CallContext.tsx` attached the processor when enabling suppression but did not reattach it to a replacement microphone track.

## Fix

Factor processor setup into `ensureKrispOnMicTrack` and call it after microphone changes. The helper checks support and the enabled setting, destroys the old processor, and attaches a new one to the current track.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
