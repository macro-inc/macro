---
pr: 2107
title: "fix(auth): invalidations on login"
date: 2026-03-24
area: "auth"
crates: []
paths:
  - "js/app/packages/app/component/EmailAuth.tsx"
  - "js/app/packages/app/component/auth/Login.tsx"
  - "js/app/packages/app/component/auth/LoginOptions.tsx"
  - "js/app/packages/core/context/user-info-gate.ts"
  - "js/app/packages/core/context/user.ts"
  - "js/app/packages/queries/auth/index.ts"
  - "js/app/packages/queries/auth/user-info.ts"
severity: user-facing
source: enriched
---

# fix(auth): invalidations on login

[#2107](https://github.com/macro-inc/macro/pull/2107), merged 2026-03-24.

## Symptom

_not recorded_

## Root cause

The login handlers refreshed user info without invalidating the rest of the query cache.

## Fix

The successful login paths now call `invalidateAllAfterLogin()` in `queries/auth/user-info.ts`. It enables the user-info query through `user-info-gate.ts` and invalidates all queries.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1072](https://github.com/macro-inc/macro/pull/1072): Addressed query and effect handling in the same authentication flow.
