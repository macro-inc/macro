---
pr: 3135
title: "fix[callkit]: guard with feature flag"
date: 2026-05-07
area: "unknown"
crates: []
paths:
  - "js/app/packages/channel/Call/use-callkit.ts"
  - "js/app/packages/core/constant/featureFlags.ts"
severity: user-facing
source: enriched
---

# fix[callkit]: guard with feature flag

[#3135](https://github.com/macro-inc/macro/pull/3135), merged 2026-05-07.

## Symptom

_not recorded_

## Root cause

`use-callkit.ts` ran iOS CallKit registration without a feature toggle.

## Fix

The setup and event-handler paths check `ENABLE_CALLKIT` before registering. `featureFlags.ts` defaults the flag to false.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
