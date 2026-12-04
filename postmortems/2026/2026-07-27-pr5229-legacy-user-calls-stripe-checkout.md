---
pr: 5229
title: "fix(onboarding): legacy user calls, stripe checkout"
date: 2026-07-27
area: "onboarding"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/Login.tsx"
  - "apps/web/src/features/auth/LoginNew.tsx"
  - "apps/web/src/features/onboarding/use-onboarding-checkout.test.ts"
  - "apps/web/src/features/onboarding/use-onboarding-checkout.ts"
  - "apps/web/src/features/setup/flow/createFlowFinish.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "apps/web/src/lib/service-clients/service-stripe/client.ts"
severity: user-facing
source: enriched
---

# fix(onboarding): legacy user calls, stripe checkout

[#5229](https://github.com/macro-inc/macro/pull/5229), merged 2026-07-27.

## Symptom

The legacy onboarding flow called an older checkout endpoint.

## Root cause

`createFlowFinish.ts` called `stripeServiceClient.createCheckoutSession` directly while the newer onboarding mutation used the V2 endpoint.

## Fix

Extract `createOnboardingCheckoutSession` and call it from both onboarding flows. Remove the legacy client methods and drive login identification from the authenticated user ID instead of invalidating user info from the effect.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/onboarding/use-onboarding-checkout.test.ts` checks that the shared helper calls the V2 endpoint and returns its URL.

## Prior art

None found.
