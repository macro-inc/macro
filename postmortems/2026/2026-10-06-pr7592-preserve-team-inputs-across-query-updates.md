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
  - "docs/AGENT_GUIDE/login.md"
severity: user-facing
source: "written"
---

# fix(onboarding): preserve team inputs across query updates

Historical record: the hosted connector provider discussed here has since been
removed. The linked PR preserves the original source paths and implementation.

[#7592](https://github.com/macro-inc/macro/pull/7592), merged 2026-10-06.

## Symptom

Refreshing onboarding suggestions could clear the team form and move focus while the user typed.

## Root cause

Changing suggestion data could remount the keyed team form, and query reads could suspend the flow.

## Fix

Use `queryReadyGate` for onboarding and related auth reads and keep the first settled team form seed stable. Remove the keyed remount so refreshes preserve user input.

## How it was found

A browser reproduction showed the form reset on suggestion updates.

## Prevention

Cover query readiness, cached data after errors, and form input in `apps/web/src/features/onboarding/queries/loadable-query.test.ts` and `views/onboarding-flow-view.test.tsx`.

## Prior art

None found.
