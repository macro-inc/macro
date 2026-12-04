---
pr: 5256
title: "fix(onboarding): limit to two emails, handle overflow on connect summary"
date: 2026-07-28
area: "onboarding"
crates:
  - "web"
paths:
  - "apps/web/src/features/setup/flow/EmailStep.tsx"
  - "apps/web/src/features/setup/flow/OnboardingFlow.tsx"
severity: user-facing
source: backfilled
---

# fix(onboarding): limit to two emails, handle overflow on connect summary

[#5256](https://github.com/macro-inc/macro/pull/5256), merged 2026-07-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- limit connected emails in onboarding to two, since only two are allowed on the base plan
- fix overflow on connection summary step

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
