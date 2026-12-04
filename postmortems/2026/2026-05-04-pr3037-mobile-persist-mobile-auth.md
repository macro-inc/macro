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
source: enriched
---

# fix[mobile]: persist mobile auth

[#3037](https://github.com/macro-inc/macro/pull/3037), merged 2026-05-04.

## Symptom

The native mobile app could send a previously signed-in user to login when its cookie or user-info result was unavailable.

## Root cause

Login detection depended on a cookie that could disappear on mobile, and native persistence did not include the user-info query.

## Fix

The app mirrors the login marker to local storage and persists user info in IndexedDB on native mobile. `Root.tsx` shows an offline retry view when a previous login is known and user info cannot be loaded.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1086](https://github.com/macro-inc/macro/pull/1086): Changed handling of the same login marker when authentication state was unavailable.
