---
pr: 10975
title: "fix(auth): allow Microsoft's sign-in origin in FusionAuth"
date: 2026-11-16
area: "auth"
crates: []
paths:
  - "infra/stacks/fusionauth-instance/origins.ts"
severity: internal
source: backfilled
---

# fix(auth): allow Microsoft's sign-in origin in FusionAuth

[#10975](https://github.com/macro-inc/macro/pull/10975), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Sign in with Microsoft ended with `invalid_origin`: Microsoft's login pages send the browser back to FusionAuth from `https://login.microsoftonline.com`, which FusionAuth did not list as an allowed origin, the same failure Google's sign-in had before its origin was added. This adds it to the origins every stack shares. The `fusionauth-instance` stack deploys only by manual dispatch, so it takes effect when that stack is deployed.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
