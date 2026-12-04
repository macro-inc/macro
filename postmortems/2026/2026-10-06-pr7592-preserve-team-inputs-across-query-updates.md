---
pr: 7592
title: "fix(onboarding): preserve team inputs across query updates"
date: 2026-10-06
area: "onboarding"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/create-app-auth-context.ts"
  - "apps/web/src/features/onboarding/create-app-onboarding-context.ts"
  - "apps/web/src/features/onboarding/queries/loadable-query.test.ts"
  - "apps/web/src/features/onboarding/queries/loadable-query.ts"
  - "apps/web/src/features/onboarding/views/onboarding-flow-view.test.tsx"
  - "apps/web/src/features/onboarding/views/team-step.tsx"
  - "apps/web/src/lib/core/context/user.ts"
  - "apps/web/src/lib/core/email-link/index.ts"
  - "apps/web/src/lib/core/pipedream/catalog.ts"
  - "apps/web/src/lib/queries/pipedream-connectors.ts"
  - "docs/AGENT_GUIDE/login.md"
severity: user-facing
source: backfilled
---

# fix(onboarding): preserve team inputs across query updates

[#7592](https://github.com/macro-inc/macro/pull/7592), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Keep the onboarding team form mounted when query data refreshes so typed workspace names, teammate addresses, and focus are preserved. Gate onboarding query reads with `queryReadyGate` to avoid suspending the flow and retain cached data after background failures.

## How it was found

_not recorded_

## Prevention

- 171 tests passed across onboarding, auth, query gates, user context, and email links.
- Frontend TypeScript check and `just check` passed.
- Reproduced the input reset in the browser before the fix. Verified the same inputs, values, and focus survive suggestion updates and simulated background query failures after the fix.
- Completed onboarding with a reset dev account through Home without a failure toast.

## Prior art

_not recorded_
