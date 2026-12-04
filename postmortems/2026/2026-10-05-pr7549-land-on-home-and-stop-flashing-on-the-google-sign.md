---
pr: 7549
title: "fix(onboarding): land on Home, and stop flashing on the Google sign-up return"
date: 2026-10-05
area: "onboarding"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/auth.tsx"
  - "apps/web/src/features/auth/browser-test/auth.browser.e2e.ts"
  - "apps/web/src/features/auth/browser-test/fixture.tsx"
  - "apps/web/src/features/auth/tests/fake-auth-context.ts"
  - "apps/web/src/features/auth/views/auth-view.test.tsx"
  - "apps/web/src/features/auth/views/auth-view.tsx"
  - "apps/web/src/features/onboarding/browser-test/fixture.tsx"
  - "apps/web/src/features/onboarding/browser-test/onboarding.browser.e2e.ts"
  - "apps/web/src/features/onboarding/components/step-fallback.tsx"
  - "apps/web/src/features/onboarding/core/next-target.test.ts"
  - "apps/web/src/features/onboarding/core/next-target.ts"
  - "apps/web/src/features/onboarding/onboarding.tsx"
  - "apps/web/src/features/onboarding/primitives/flow-finish.test.ts"
  - "apps/web/src/features/onboarding/primitives/flow-finish.ts"
  - "apps/web/src/features/onboarding/primitives/onboarding-flow.ts"
  - "apps/web/src/features/onboarding/tests/fake-onboarding-context.ts"
  - "apps/web/src/features/onboarding/views/onboarding-flow-view.test.tsx"
  - "apps/web/src/features/onboarding/views/onboarding-flow-view.tsx"
  - "apps/web/src/features/onboarding/views/onboarding-pending-view.tsx"
  - "apps/web/src/lib/constants/defaultRoute.ts"
  - "docs/AGENT_GUIDE/login.md"
severity: user-facing
source: enriched
---

# fix(onboarding): land on Home, and stop flashing on the Google sign-up return

[#7549](https://github.com/macro-inc/macro/pull/7549), merged 2026-10-05.

## Symptom

Returning from Google sign-up could flash the signed-out slide and a loading placeholder. Completing onboarding without a deep link opened Getting Started.

## Root cause

The auth view showed signed-out content while resolving the session, and the onboarding flow restored the known step after first render.

## Fix

Supply an onboarding pending slot to `AuthView` and restore the step synchronously in `createOnboardingFlow`. Default completion to Home when no next target is supplied.

## How it was found

A latency-enabled browser harness reproduced the three-screen sequence on the sign-up return.

## Prevention

Cover cold sign-up in `auth.browser.e2e.ts` and first render in `auth-view.test.tsx` and `onboarding-flow-view.test.tsx`.

## Prior art

None found.
