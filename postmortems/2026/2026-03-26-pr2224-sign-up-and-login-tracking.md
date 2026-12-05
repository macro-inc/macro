---
pr: 2224
title: "fix(analytics): sign up and login tracking"
date: 2026-03-26
area: "analytics"
crates: []
paths:
  - "js/app/packages/app/component/auth/Login.tsx"
  - "js/app/packages/app/component/auth/LoginOptions.tsx"
  - "js/app/packages/app/index.tsx"
severity: user-facing
source: enriched
---

# fix(analytics): sign up and login tracking

[#2224](https://github.com/macro-inc/macro/pull/2224), merged 2026-03-26.

## Symptom

_not recorded_

## Root cause

The email login event in `Login.tsx` omitted its method, and `LoginOptions.tsx` did not send explicit events for identity-provider login and signup.

## Fix

Email login sends `method: 'email'`. Both identity-provider paths track login or signup according to the current mode and include the provider method. `index.tsx` removes its deferred analytics initialization call.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
