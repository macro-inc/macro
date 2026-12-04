---
pr: 3610
title: "fix(login): auto focus email and otp inputs across stages"
date: 2026-05-28
area: "login"
crates: []
paths:
  - "js/app/packages/app/component/auth/LoginNew.tsx"
severity: user-facing
source: enriched
---

# fix(login): auto focus email and otp inputs across stages

[#3610](https://github.com/macro-inc/macro/pull/3610), merged 2026-05-28.

## Symptom

The email and one-time code fields could miss autofocus during the login step transition.

## Root cause

`FormInput` in `LoginNew.tsx` focused after a 1 ms timer, but the Stepper could still have the input detached during its out-in transition.

## Fix

`FormInput` retries on animation frames until the input is connected, then focuses it with `preventScroll`. This waits for the field to be attached before trying to focus it.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
