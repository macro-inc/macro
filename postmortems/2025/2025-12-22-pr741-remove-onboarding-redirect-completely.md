---
pr: 741
title: "fix(auth): remove onboarding redirect completely"
date: 2025-12-22
area: "auth"
crates: []
paths:
  - "js/app/packages/app/component/Root.tsx"
severity: user-facing
source: enriched
---

# fix(auth): remove onboarding redirect completely

[#741](https://github.com/macro-inc/macro/pull/741), merged 2025-12-22.

## Symptom

Unauthenticated users opening the base path were redirected to onboarding.

## Root cause

The unauthenticated branch of `BasePathComponent` in `Root.tsx` returned a redirect to `/onboarding`.

## Fix

Change the redirect target in `BasePathComponent` to `/signup`. Unauthenticated base-path visits now enter signup directly.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#29](https://github.com/macro-inc/macro/pull/29): Earlier fix involving onboarding routing in the same root component.
