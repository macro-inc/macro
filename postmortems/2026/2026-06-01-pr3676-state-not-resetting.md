---
pr: 3676
title: "fix(onboarding): state not resetting"
date: 2026-06-01
area: "onboarding"
crates: []
paths:
  - "js/app/packages/app/component/interactive-onboarding/InteractiveOnboarding.tsx"
severity: user-facing
source: enriched
---

# fix(onboarding): state not resetting

[#3676](https://github.com/macro-inc/macro/pull/3676), merged 2026-06-01.

## Symptom

Resetting interactive onboarding could leave state from the previous sandbox session.

## Root cause

`InteractiveOnboardingInner` reset tutorial state and the continue controls without
resetting the sandbox.

## Fix

`js/app/packages/app/component/interactive-onboarding/InteractiveOnboarding.tsx` adds
`resetSandbox` to the reset operation. It batches the sandbox, tutorial, and control
updates together.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
