---
pr: 13049
title: "fix(teammate): drop the CAPTCHA area's unused telemetry imports"
date: 2026-12-02
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/captcha/index.ts"
severity: user-facing
source: backfilled
---

# fix(teammate): drop the CAPTCHA area's unused telemetry imports

[#13049](https://github.com/macro-inc/macro/pull/13049), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Main fails Biome on two imports in `packages/teammate/behavior/capabilities/captcha/index.ts` that nothing uses since the plain-code solve replaced the solver process.

## Fix

Remove the `agentTelemetryId` and `telemetryEnvironment` imports. Lint-only.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
