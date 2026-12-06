---
pr: 2396
title: "fix[mobile]: more robust touch check"
date: 2026-04-06
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/mobile/isTouchDevice.ts"
severity: user-facing
source: enriched
---

# fix[mobile]: more robust touch check

[#2396](https://github.com/macro-inc/macro/pull/2396), merged 2026-04-06.

## Symptom

Some Android touch devices were classified as non-touch.

## Root cause

`isTouchDevice.ts` required both a coarse primary pointer and no hover capability.

## Fix

The helper now bases its cached result on the coarse-pointer media query. Devices with a coarse primary pointer pass even if the hover query reports support.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
