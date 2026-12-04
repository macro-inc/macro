---
pr: 3037
title: "fix[mobile]: persist mobile auth"
date: 2026-05-04
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/core/auth/logout.ts"
  - "js/app/packages/core/util/cookies.ts"
  - "js/app/packages/queries/persistence-scopes.ts"
  - "js/app/packages/queries/persistence.ts"
severity: user-facing
source: backfilled
---

# fix[mobile]: persist mobile auth

[#3037](https://github.com/macro-inc/macro/pull/3037), merged 2026-05-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Multi-pronged fix for auth persistence on mobile.

1. Add `userInfo` query to IDB persistence in native tauri app.
2. Mirror log-in state for `hasLoginCookie()` (which currently gets stored in a cookie which gets wiped on mobile) to localStorage.
3. When `userInfo` query fails (e.g. no service AND no persisted query), but user previously logged in, do not redirect to login, but to Offline Fallback with button to retry.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
