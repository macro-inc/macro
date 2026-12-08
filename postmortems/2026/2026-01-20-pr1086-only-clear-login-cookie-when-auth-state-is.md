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
source: enriched
---

# fix(auth): only clear login cookie when auth state is actually known

[#1086](https://github.com/macro-inc/macro/pull/1086), merged 2026-01-20.

## Symptom

An error from the user-info query could clear the login cookie.

## Root cause

`ConfiguredGlobalAppStateProvider` skipped writes while loading, then treated missing
authentication data as unauthenticated even after a query error.

## Fix

`js/app/packages/app/component/Root.tsx` uses `useSyncLoginCookie` to update the cookie
only when the user-info query succeeds. Cookie options and update logic live in
`js/app/packages/core/util/cookies.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1072](https://github.com/macro-inc/macro/pull/1072): Also fixes auth query and effect sequencing in the root component.
