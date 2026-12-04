---
pr: 2918
title: "fix(call): improve mic noise suppression"
date: 2026-04-28
area: "call"
crates: []
paths:
  - "js/app/packages/channel/Call/CallContext.tsx"
severity: user-facing
source: backfilled
---

# fix(call): improve mic noise suppression

[#2918](https://github.com/macro-inc/macro/pull/2918), merged 2026-04-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

What changed:
 - Re-enabled native browser noiseSuppression + voiceIsolation as a fallback when Krisp is unsupported or fails to attach.
 - Applies the same mic capture options on join, unmute, and mic device switch.
 - Avoids stale/double Krisp processors and properly awaits/destroys them.
 - Switched Krisp quality from high to medium to reduce CPU overload / muddy audio while still using Krisp when available.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
