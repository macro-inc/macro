---
pr: 13174
title: "fix(teammate): carry wake IDs on side model calls"
date: 2026-12-03
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/ARCHITECTURE.md"
  - "packages/teammate/behavior/agent/pi/test/pi.test.ts"
  - "packages/teammate/behavior/agent/wake.ts"
  - "packages/teammate/behavior/agent/wakes.ts"
  - "packages/teammate/behavior/capabilities/people/test/wiring.test.ts"
  - "packages/teammate/behavior/context/side.ts"
  - "packages/teammate/behavior/context/test/side-google.test.ts"
  - "packages/teammate/behavior/events/handlers/calls.ts"
  - "packages/teammate/behavior/events/handlers/people.ts"
  - "packages/teammate/index.ts"
severity: user-facing
source: enriched
---

# fix(teammate): carry wake IDs on side model calls

[#13174](https://github.com/macro-inc/macro/pull/13174), merged 2026-12-03.

## Symptom

Side model calls made within an existing wake could miss that wake's spending-cap finish window.

## Root cause

Side requests omitted the current wake ID, including requests launched by capability subprocesses and later appraisal.

## Fix

`agent/wakes.ts` tracks the current wake, and `context/side.ts` attaches its ID to side calls. Appraisal carries the original reply wake ID, while standalone calls begin separate work.

## How it was found

_not recorded_

## Prevention

`agent/pi/test/pi.test.ts`, `capabilities/people/test/wiring.test.ts`, and `context/test/side-google.test.ts` cover wake propagation.

## Prior art

- [#12870](https://github.com/macro-inc/macro/pull/12870): Added the spending cap and finish-window policy.
