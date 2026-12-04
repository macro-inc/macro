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
source: backfilled
---

# fix(teammate): carry wake IDs on side model calls

[#13174](https://github.com/macro-inc/macro/pull/13174), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A side model call made for an existing wake needs that wake's ID at the model gateway so the spending cap in #12870 can apply its finish window.

## Fix

- Attach the existing wake ID to side requests made in a Pi wake or its capability subprocess.
- Carry the reply wake ID into the asynchronous appraisal.
- Keep standalone call-watcher judgments as new work for the spending cap.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/behavior/agent/pi/test/pi.test.ts`
- `packages/teammate/behavior/capabilities/people/test/wiring.test.ts`
- `packages/teammate/behavior/context/test/side-google.test.ts`

## Prior art

_not recorded_
