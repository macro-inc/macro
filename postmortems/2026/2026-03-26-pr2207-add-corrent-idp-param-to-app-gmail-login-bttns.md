---
pr: 2207
title: "fix(auth): add corrent idp param to app gmail login bttns"
date: 2026-03-26
area: "auth"
crates: []
paths:
  - "js/app/packages/app/component/auth/LoginOptions.tsx"
  - "js/app/packages/app/component/auth/Signup.tsx"
  - "js/app/packages/app/component/interactive-onboarding/InteractiveOnboarding.tsx"
  - "js/app/packages/core/auth/email.ts"
severity: user-facing
source: enriched
---

# fix(auth): add corrent idp param to app gmail login bttns

[#2207](https://github.com/macro-inc/macro/pull/2207), merged 2026-03-26.

## Symptom

The Google buttons in the app's login flow selected the generic Google identity provider.

## Root cause

`LoginOptions` in `LoginOptions.tsx` passed the literal `google` to `startSsoLogin`.

## Fix

Pass `GOOGLE_GMAIL_IDP`, defined as `google_gmail` in `auth/email.ts`. Reuse `LoginOptions` in signup mode with the signup-specific label and options.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
