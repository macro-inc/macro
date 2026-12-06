---
pr: 7544
title: "fix(onboarding): one click per step, and a sign-in link on sign-up"
date: 2026-10-05
area: "onboarding"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/auth.tsx"
  - "apps/web/src/features/auth/browser-test/auth.browser.e2e.ts"
  - "apps/web/src/features/auth/browser-test/fixture.tsx"
  - "apps/web/src/features/auth/views/auth-view.test.tsx"
  - "apps/web/src/features/auth/views/auth-view.tsx"
  - "apps/web/src/features/onboarding/browser-test/fixture-keys.ts"
  - "apps/web/src/features/onboarding/browser-test/fixture.tsx"
  - "apps/web/src/features/onboarding/browser-test/onboarding.browser.e2e.ts"
  - "apps/web/src/features/onboarding/components/motion/security-handoff.ts"
  - "apps/web/src/features/onboarding/components/sign-in-instead.tsx"
  - "apps/web/src/features/onboarding/onboarding.tsx"
  - "apps/web/src/features/onboarding/views/signup-journey-view.test.tsx"
  - "apps/web/src/features/onboarding/views/signup-journey-view.tsx"
  - "docs/AGENT_GUIDE/login.md"
severity: user-facing
source: enriched
---

# fix(onboarding): one click per step, and a sign-in link on sign-up

[#7544](https://github.com/macro-inc/macro/pull/7544), merged 2026-10-05.

## Symptom

Early sign-up steps appeared before they would accept a click, so users often had to click twice. The first step also lacked a sign-in shortcut.

## Root cause

`security-handoff.ts` kept the slide inert for the full decorative animation, including after the incoming step appeared.

## Fix

Release the interaction lock at the fade-in delay and let a new click stop the remaining animation. Add the Sign in instead action to the first step and route it to login through the auth host.

## How it was found

A real-browser probe with motion enabled found that clicks at 300 and 500 milliseconds were ignored.

## Prevention

`auth-view.test.tsx` and `signup-journey-view.test.tsx` cover the sign-in action. The added onboarding browser test covers clicking during the transition.

## Prior art

None found.
