---
pr: 4109
title: "fix(email): stop double email init on login"
date: 2026-06-16
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/auth/Login.tsx"
  - "js/app/packages/app/component/auth/LoginNew.tsx"
severity: user-facing
source: backfilled
---

# fix(email): stop double email init on login

[#4109](https://github.com/macro-inc/macro/pull/4109), merged 2026-06-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Login fired `initEmailLink()` from both the per-method handlers (the session-token `createEffect` / `onComplete`) and `PostLoginRedirect`'s `onMount` — which mounts the instant auth completes — so every login double-POSTed `/ni` and could start duplicate backfills. Make the per-method handlers the sole init owner and have `PostLoginRedirect` only navigate (in both `LoginNew` and the flag-fallback `LoginOld`). Signup is unaffected — `PostSignupRedirect` is its only init, so there was never a duplicate there.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
