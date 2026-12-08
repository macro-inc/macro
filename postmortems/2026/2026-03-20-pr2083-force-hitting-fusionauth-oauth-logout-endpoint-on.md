---
pr: 2083
title: "fix: force hitting fusionauth oauth logout endpoint on client"
date: 2026-03-20
area: "repo"
crates: []
paths:
  - "js/app/bun.lock"
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/core/auth/logout.ts"
  - "js/app/packages/core/constant/servers.ts"
severity: user-facing
source: enriched
---

# fix: force hitting fusionauth oauth logout endpoint on client

[#2083](https://github.com/macro-inc/macro/pull/2083), merged 2026-03-20.

## Symptom

Client logout could leave the identity provider session active.

## Root cause

`Account.tsx` sent `useLogout` to the current app origin, and `logout.ts` made that redirect optional. The browser did not visit the OAuth logout route.

## Fix

`useLogout` always redirects to the configured logout destination after its local logout work. `servers.ts` defines the OAuth logout route for hosted environments, and `Account.tsx` no longer supplies a destination.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
