---
pr: 1181
title: "fix(email): Don't stall if init fails on signup"
date: 2026-01-26
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/EmailAuth.tsx"
severity: user-facing
source: enriched
---

# fix(email): Don't stall if init fails on signup

[#1181](https://github.com/macro-inc/macro/pull/1181), merged 2026-01-26.

## Symptom

Signup could get stuck on a black screen if email link initialization failed.

## Root cause

The OAuth callback in `EmailAuth.tsx` only navigated to the success path on successful initialization.

## Fix

Rename the component to `EmailSignupCallback` and call the same success-path navigation on failure and success. Failure still surfaces a toast while signup proceeds.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#392](https://github.com/macro-inc/macro/pull/392): Earlier change requiring email link initialization in the callback flow.
