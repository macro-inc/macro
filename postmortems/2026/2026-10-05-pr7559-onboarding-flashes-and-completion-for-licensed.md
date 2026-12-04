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
source: backfilled
---

# Fix onboarding flashes and completion for licensed users

[#7559](https://github.com/macro-inc/macro/pull/7559), merged 2026-10-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fix onboarding that repeatedly flashes while signed out or refreshing a session, and prevent successful setup from showing a failure toast. Users who already have a paid license now finish directly from the team step instead of briefly visiting the plan page.

## How it was found

_not recorded_

## Prevention

- 106 tests passed across the onboarding and auth-view suites.
- `just check` passed (existing warning-only promise style findings).
- Full TypeScript check passed using CI's command: `bun run --bun --silent tsc --project ./tsconfig.json`.
- Reproduced and verified in the local frontend against dev: stable signed-out signup, successful completion without the false failure toast, and licensed team members going directly from the team step to Home.

## Prior art

_not recorded_
