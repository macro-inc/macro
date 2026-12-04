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
source: backfilled
---

# fix(onboarding): one click per step, and a sign-in link on sign-up

[#7544](https://github.com/macro-inc/macro/pull/7544), merged 2026-10-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

**Every step needed two clicks.** The story handoff (welcome → interests → security → work email) marked the content `inert` for its whole ~1.3s flight. The next slide was visible after about 270ms, so a click on it was dropped. A real-browser probe with motion on confirmed it: a single click 300ms or 500ms after a slide appeared did nothing, and only the second click advanced.

Interaction now returns as soon as the incoming step starts fading in (`CONTENT_FADE_DELAY_MS`):
- That short window still absorbs an accidental double-click on the outgoing button.
- A click during the rest of the decorative flight cancels the flight cleanly.
- Later steps (inbox, tools, team, plan) already took one click; the probe confirms it.

**Sign in instead.** The first sign-up slide shows "Already have an account? Sign in instead" below the color picker. It opens `/login`. It's a host slot: `AuthView.onSignIn` → the journey → `SignInInstead`.

## How it was found

_not recorded_

## Prevention

- New browser test, with motion on: it clicks once, 400ms after each slide, and expects it to advance. It fails against the old handoff and passes with the fix.
- New auth browser test: sign-up → Sign in instead → sign in with a code → into the app.
- Vitest: the link appears only on the first slide, and the slot reaches `AuthView`'s handler.
- `vitest` (onboarding + auth): 132 passed. `just test-signup-browser`: 12 + 9 passed. Type-check clean.

## Prior art

_not recorded_
