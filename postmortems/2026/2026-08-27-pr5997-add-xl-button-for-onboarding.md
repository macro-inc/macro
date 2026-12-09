---
pr: 5997
title: "fix(style): add xl button for onboarding"
date: 2026-08-27
area: "style"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Button.test.tsx"
  - "apps/web/src/components/ui/components/Button.tsx"
  - "apps/web/src/components/ui/components/ButtonGroup.tsx"
  - "apps/web/src/features/auth/Login.tsx"
  - "apps/web/src/features/auth/mobile-onboarding/MobileAuthWelcome.tsx"
  - "apps/web/src/features/auth/mobile-onboarding/MobileOnboarding.tsx"
  - "apps/web/src/features/auth/mobile-onboarding/OnboardingConnectAccounts.tsx"
  - "apps/web/src/features/auth/mobile-onboarding/OnboardingCreateAccount.tsx"
  - "apps/web/src/features/onboarding/InteractiveOnboardingModal.tsx"
  - "apps/web/src/features/setup/flow/PlanStep.tsx"
  - "apps/web/src/features/setup/flow/shared.tsx"
  - "apps/web/src/lib/core/internal/ThemeDebug.tsx"
severity: user-facing
source: enriched
---

# fix(style): add xl button for onboarding

[#5997](https://github.com/macro-inc/macro/pull/5997), merged 2026-08-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Add an `xl` size to `components/ui/components/Button.tsx` and support it in `ButtonGroup.tsx`. Apply it to login and onboarding actions, including the plan step.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/components/ui/components/Button.test.tsx` for the new size.

## Prior art

None found.
