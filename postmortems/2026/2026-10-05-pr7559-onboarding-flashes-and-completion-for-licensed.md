---
pr: 7559
title: "Fix onboarding flashes and completion for licensed users"
date: 2026-10-05
area: "unknown"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/auth.tsx"
  - "apps/web/src/features/auth/browser-test/fixture.tsx"
  - "apps/web/src/features/auth/views/auth-view.test.tsx"
  - "apps/web/src/features/auth/views/auth-view.tsx"
  - "apps/web/src/features/onboarding/components/team-panels.tsx"
  - "apps/web/src/features/onboarding/create-app-onboarding-context.ts"
  - "apps/web/src/features/onboarding/primitives/onboarding-flow.ts"
  - "apps/web/src/features/onboarding/views/onboarding-flow-view.test.tsx"
  - "apps/web/src/features/onboarding/views/onboarding-flow-view.tsx"
  - "apps/web/src/features/onboarding/views/plan-step.test.tsx"
  - "apps/web/src/features/onboarding/views/plan-step.tsx"
  - "apps/web/src/features/onboarding/views/team-step.tsx"
  - "apps/web/src/lib/queries/auth/tutorial.ts"
  - "apps/web/src/lib/queries/auth/user-info.ts"
  - "docs/AGENT_GUIDE/login.md"
severity: user-facing
source: enriched
---

# Fix onboarding flashes and completion for licensed users

[#7559](https://github.com/macro-inc/macro/pull/7559), merged 2026-10-05.

## Symptom

Onboarding could flash on signed-out loads or session refresh, and successful setup could display an error toast. Licensed members could briefly see the plan step.

## Root cause

The auth view keyed signed-in content on the changing user object, and onboarding flow could advance before confirmed completion state reached the account cache.

## Fix

`auth-view.tsx` keeps the same account's view mounted across refreshes. The onboarding flow saves its record before tutorial completion, publishes the confirmed flag for that account, and takes licensed users directly from the team step to the workspace.

## How it was found

The behaviors were reproduced in a local frontend connected to development services.

## Prevention

`apps/web/src/features/auth/views/auth-view.test.tsx` and the onboarding `views/onboarding-flow-view.test.tsx` and `views/plan-step.test.tsx` cover auth stability, completion, and plan behavior.

## Prior art

- [#7549](https://github.com/macro-inc/macro/pull/7549): Addressed onboarding flashing and navigation after signup.
- [#7544](https://github.com/macro-inc/macro/pull/7544): Addressed repeated actions during onboarding steps.
