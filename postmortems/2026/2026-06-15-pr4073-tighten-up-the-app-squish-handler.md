---
pr: 4073
title: "fix(mobile web): tighten up the app squish handler"
date: 2026-06-15
area: "mobile web"
crates: []
paths:
  - "js/app/packages/app/component/useAppSquishHandlers.ts"
severity: user-facing
source: backfilled
---

# fix(mobile web): tighten up the app squish handler

[#4073](https://github.com/macro-inc/macro/pull/4073), merged 2026-06-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

We now require a focusin event to precede a window viewport change in order to take viewport change as evidence of virtual keyboard appearing. Additionally, as a fallback, we introduce, only for mobile web, a one second poll while the virtual keyboard signal is set true, confirming that an input element is still focussed.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
