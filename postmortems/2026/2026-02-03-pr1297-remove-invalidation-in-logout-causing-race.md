---
pr: 1297
title: "fix(auth): remove invalidation in logout causing race condition"
date: 2026-02-03
area: "auth"
crates: []
paths:
  - "js/app/packages/core/auth/logout.ts"
severity: user-facing
source: enriched
---

# fix(auth): remove invalidation in logout causing race condition

[#1297](https://github.com/macro-inc/macro/pull/1297), merged 2026-02-03.

## Symptom

_not recorded_

## Root cause

`useLogout` in `core/auth/logout.ts` invalidated user info after resetting the query cache, leaving a refetch able to race with logout.

## Fix

Removed `invalidateUserInfo` from logout. The reset no longer triggers that additional invalidation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
