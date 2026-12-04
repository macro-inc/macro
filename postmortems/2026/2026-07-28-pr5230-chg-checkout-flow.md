---
pr: 5230
title: "fix(onboarding): chg checkout flow"
date: 2026-07-28
area: "onboarding"
crates:
  - "web"
paths:
  - "apps/web/src/features/onboarding/use-onboarding-checkout.test.ts"
  - "apps/web/src/features/onboarding/use-onboarding-checkout.ts"
  - "apps/web/src/features/setup/flow/OnboardingFlow.tsx"
  - "apps/web/src/features/setup/flow/PlanStep.tsx"
  - "apps/web/src/features/setup/flow/createFlowFinish.ts"
  - "apps/web/src/lib/service-clients/service-stripe/client.ts"
severity: user-facing
source: enriched
---

# fix(onboarding): chg checkout flow

[#5230](https://github.com/macro-inc/macro/pull/5230), merged 2026-07-28.

## Symptom

Onboarding checkout could return a user to Welcome rather than the unfinished plan step.

## Root cause

`use-onboarding-checkout.ts` sent successful checkouts to the Welcome route. `OnboardingFlow.tsx` used one callback to start checkout and finish premium onboarding.

## Fix

The checkout helper sends success and cancel back to Onboarding with distinct query parameters. `OnboardingFlow.tsx` separates starting checkout from finishing onboarding, and `PlanStep.tsx` handles the return state.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/onboarding/use-onboarding-checkout.test.ts` updates expectations for the checkout redirect.

## Prior art

None found.
