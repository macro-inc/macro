---
pr: 2090
title: "fix(analytics): user not identified if already authenticated"
date: 2026-03-20
area: "analytics"
crates: []
paths:
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/app/component/auth/Login.tsx"
severity: user-facing
source: enriched
---

# fix(analytics): user not identified if already authenticated

[#2090](https://github.com/macro-inc/macro/pull/2090), merged 2026-03-20.

## Symptom

Analytics missed identification when the app opened with an existing authenticated session.

## Root cause

`UserInfoSideEffects` in `Root.tsx` used the user-info query directly and called a module-level analytics helper.

## Fix

Watch authenticated user context and invoke the analytics provider's `identify`. Guard the call with the provider's identification state and a local flag so it runs once.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
