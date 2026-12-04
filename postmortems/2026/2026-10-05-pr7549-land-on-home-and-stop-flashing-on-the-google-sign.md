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
source: backfilled
---

# fix(onboarding): land on Home, and stop flashing on the Google sign-up return

[#7549](https://github.com/macro-inc/macro/pull/7549), merged 2026-10-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

**Land on Home.** Finishing or bypassing onboarding without a `?next` deep link now goes to `/home` instead of `/getting-started`. `AFTER_SETUP_ROUTE` is removed, since nothing else used it.

**Sign-up flashing.** I added cold-load latency to the harness and recorded the return from Google sign-up. On that reload the page showed three different screens in about a second:

| | Before | After |
|---|---|---|
| Session loading | the **signed-out** "Connect your work email" slide, with a live Connect button | onboarding's own frame with the pulsing mark |
| Session resolves | onboarding's loading placeholder for a frame | the restored work step, already painted |
| Data lands | the work step | the same step: "Checking connection…" becomes ready |

Fixes:
- **`AuthView`:** takes a `pending` slot that renders while the session resolves. Desktop sign-up passes `OnboardingPending`, the same dark frame, so the return reads as one screen settling.
- **The flow:** restores a known viewer's step before the first render (`createOnboardingFlow`), so it never paints the placeholder in between.

## How it was found

_not recorded_

## Prevention

- **Fakes:** both take a latency option (`?latency=ms` in the harnesses), and the auth harness gets `?sso=cookie`, a production-web return where cookies are already set and there's no `?token=`.
- **Browser regression test:** a Google sign-up return at 500ms latency must never show the signed-out slide, or the placeholder once a step is visible. It fails on the previous code (`signedOut: true`) and passes now.
- **Vitest:** `AuthView` shows the pending slot while the session loads, and the flow view paints the resumed step synchronously.
- `vitest` (onboarding + auth): 133 passed. `just test-signup-browser`: 12 + 10 passed. Type-check clean.
- Recorded a real email-code sign-in on dev for a `@macro.com` account that auto-joins the team. That path was already smooth, so the flashing was specific to the Google return's cold load.

## Prior art

_not recorded_
