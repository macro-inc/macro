---
pr: 392
title: "fix(email): need to call init always to set link"
date: 2025-12-01
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/EmailAuth.tsx"
  - "js/app/packages/core/email-link/index.ts"
severity: user-facing
source: enriched
---

# fix(email): need to call init always to set link

[#392](https://github.com/macro-inc/macro/pull/392), merged 2025-12-01.

## Symptom

Connecting email or signing up could leave the email service without a link even after single sign-on succeeded.

## Root cause

The email linking refactor assumed single sign-on created the email service link, but the link is created by `emailClient.init`.

## Fix

Update `app/component/EmailAuth.tsx` and `core/email-link/index.ts` to attempt initialization on connect and signup. Classify a 400 as `AlreadyInitialized` and continue the callback successfully when that result is returned.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
