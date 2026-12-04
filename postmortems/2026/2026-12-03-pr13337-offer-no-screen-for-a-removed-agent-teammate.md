---
pr: 13337
title: "fix(agent-screen): offer no Screen for a removed agent teammate"
date: 2026-12-03
area: "agent-screen"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-screen/core/watchable-harness.test.ts"
  - "apps/web/src/features/agent-screen/core/watchable-harness.ts"
  - "apps/web/src/features/agent-screen/screen-user-action.ts"
severity: user-facing
source: backfilled
---

# fix(agent-screen): offer no Screen for a removed agent teammate

[#13337](https://github.com/macro-inc/macro/pull/13337), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A removed agent teammate's DM header still offered **Screen**, though its computer goes with it.

## Fix

The decision of which computer to offer moves into a pure function, `watchableHarnessId` (`features/agent-screen/core/watchable-harness.ts`, with a unit test). It offers none for an agent whose account is deactivated, as a removed teammate's is. That hides Screen in the DM header and View screen on the member card alike.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-screen/core/watchable-harness.test.ts`

## Prior art

_not recorded_
