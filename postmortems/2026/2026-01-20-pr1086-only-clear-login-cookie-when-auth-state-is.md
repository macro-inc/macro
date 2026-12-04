---
pr: 1086
title: "fix(auth): only clear login cookie when auth state is actually known"
date: 2026-01-20
area: "auth"
crates: []
paths:
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/app/component/auth/Login.tsx"
  - "js/app/packages/app/component/auth/Shared.tsx"
  - "js/app/packages/app/util/updateCookie.ts"
  - "js/app/packages/core/util/cookies.ts"
severity: user-facing
source: backfilled
---

# fix(auth): only clear login cookie when auth state is actually known

[#1086](https://github.com/macro-inc/macro/pull/1086), merged 2026-01-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- cleand up login cookie setting
- fixes bug where cookie gets unset if query errors out.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
