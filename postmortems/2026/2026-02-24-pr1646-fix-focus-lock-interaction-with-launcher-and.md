---
pr: 1646
title: "fix(focus): fix focus lock interaction with launcher and popover splits"
date: 2026-02-24
area: "focus"
crates: []
paths:
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
  - "js/app/packages/core/util/createControlledOpenSignal.ts"
severity: user-facing
source: enriched
---

# fix(focus): fix focus lock interaction with launcher and popover splits

[#1646](https://github.com/macro-inc/macro/pull/1646), merged 2026-02-24.

## Symptom

Opening a popover split from the Launcher interfered with focus restoration.

## Root cause

The Launcher closed before the new popover could acquire the focus lock. The controlled-open signal also updated state before capturing the focused element.

## Fix

Open the popover before closing the Launcher. Acquire its lock before state changes in `layoutManager.ts` and release it through the popover's handle on close. Capture focus before updating the signal in `createControlledOpenSignal.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
