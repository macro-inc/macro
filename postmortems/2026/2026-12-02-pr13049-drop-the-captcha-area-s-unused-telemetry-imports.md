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
source: enriched
---

# fix(teammate): drop the CAPTCHA area's unused telemetry imports

[#13049](https://github.com/macro-inc/macro/pull/13049), merged 2026-12-02.

## Symptom

Biome failed on main with two unused imports in the teammate CAPTCHA capability.

## Root cause

`packages/teammate/behavior/capabilities/captcha/index.ts` kept telemetry imports after the code using them was replaced.

## Fix

The file drops `agentTelemetryId` and `telemetryEnvironment`. Removing the unused imports resolves the lint failure.

## How it was found

Biome flagged both imports on main.

## Prevention

No new regression test added.

## Prior art

None found.
