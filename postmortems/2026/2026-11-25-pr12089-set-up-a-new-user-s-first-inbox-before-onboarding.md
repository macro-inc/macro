---
pr: 12089
title: "fix(onboarding): set up a new user's first inbox before onboarding"
date: 2026-11-25
area: "onboarding"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/FirstRunEmailSync.tsx"
  - "apps/web/src/components/app/FirstRunSetup.test.ts"
  - "apps/web/src/components/app/FirstRunSetup.ts"
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/tests/email-e2e/link-first-inbox.spec.ts"
severity: user-facing
source: enriched
---

# fix(onboarding): set up a new user's first inbox before onboarding

[#12089](https://github.com/macro-inc/macro/pull/12089), merged 2026-11-25.

## Symptom

First-time users returning directly to the app from SSO could enter onboarding without the inbox they had just signed in with.

## Root cause

The chrome ran inbox initialization and onboarding redirect in separate effects. Navigation could unmount the initializer before `POST /email/init` ran.

## Fix

`FirstRunSetup.ts` sequences inbox initialization before the onboarding redirect in one effect. `Layout.tsx` uses that shared setup path.

## How it was found

The phone browser sign-up test failed after mobile browsers began taking the onboarding redirect.

## Prevention

`apps/web/src/components/app/FirstRunSetup.test.ts` and `apps/web/tests/email-e2e/link-first-inbox.spec.ts` cover initialization and navigation order.

## Prior art

None found.
