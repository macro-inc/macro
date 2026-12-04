---
pr: 12783
title: "fix(billing): keep desktop onboarding usable after abandoning checkout"
date: 2026-12-01
area: "billing"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/first-run-from-invite.test.tsx"
  - "apps/web/src/features/auth/browser-test/fixture.tsx"
  - "apps/web/src/features/onboarding/browser-test/fixture.tsx"
  - "apps/web/src/features/onboarding/core/checkout.test.ts"
  - "apps/web/src/features/onboarding/core/checkout.ts"
  - "apps/web/src/features/onboarding/create-app-onboarding-context.ts"
  - "apps/web/src/features/onboarding/onboarding.tsx"
  - "apps/web/src/features/onboarding/primitives/flow-finish.test.ts"
  - "apps/web/src/features/onboarding/primitives/flow-finish.ts"
  - "apps/web/src/features/onboarding/views/onboarding-flow-view.test.tsx"
  - "apps/web/src/features/onboarding/views/onboarding-flow-view.tsx"
  - "docs/agent-guide/onboarding.md"
severity: user-facing
source: backfilled
---

# fix(billing): keep desktop onboarding usable after abandoning checkout

[#12783](https://github.com/macro-inc/macro/pull/12783), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

https://macro.com/app/task/01a23228-efa3-7138-99fc-016fa39ba195 (Macro agent session: https://macro.com/app/agent/b39a56b3-9ef5-5f97-90d1-2410b32c0e74)

## Fix

The onboarding host now reports whether hosted checkout unloaded the page or opened in the system browser (desktop), and the plan step releases its busy flag in the second case so Start trial and Continue with Free stay available. Onboarding checkout return URLs use the web origin, which the browser can open after checkout.

## How it was found

_not recorded_

## Prevention

Added a `flow-finish` unit test and an `OnboardingFlowView` test (checkout opens in the browser, then checkout again, then Continue with Free completes onboarding); both fail without the fix. Onboarding vitest suite (200 tests), `bun run type-check` and `just check` pass. Not run in the desktop app itself.

## Prior art

_not recorded_
