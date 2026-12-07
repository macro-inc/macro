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
source: enriched
---

# fix(billing): keep desktop onboarding usable after abandoning checkout

[#12783](https://github.com/macro-inc/macro/pull/12783), merged 2026-12-01.

## Symptom

Opening checkout from desktop onboarding could leave both plan actions disabled after returning without completing checkout.

## Root cause

`startPremiumCheckout` kept `finishing` set on the assumption that redirecting unloaded the page. The desktop shell opened the browser without unloading it.

## Fix

The onboarding host reports whether checkout unloads the page or opens externally. `flow-finish.ts` clears the busy state after an external open, and checkout return URLs use the web origin.

## How it was found

Code inspection traced the lingering busy state to the desktop redirect path.

## Prevention

`checkout.test.ts`, `flow-finish.test.ts`, and `onboarding-flow-view.test.tsx` cover checkout and plan controls.

## Prior art

None found.
