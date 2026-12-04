---
pr: 1382
title: "fix: do not attempt to register user in passwordless flow"
date: 2026-02-06
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/login/passwordless.rs"
severity: user-facing
source: backfilled
---

# fix: do not attempt to register user in passwordless flow

[#1382](https://github.com/macro-inc/macro/pull/1382), merged 2026-02-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

We used to need to register users in the passwordless flow but this happens in the `user.create.complete` webhook now.

Having the registration here as well was causing unexpected errors in fusionauth

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
