---
pr: 807
title: "fix: remove type safety for get user email names"
date: 2026-01-06
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/user/post_get_names_with_email.rs"
severity: user-facing
source: backfilled
---

# fix: remove type safety for get user email names

[#807](https://github.com/macro-inc/macro/pull/807), merged 2026-01-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR removes the type safety around enforcing you pass in MacroUserId as there is currently an issue with serialization failures causing a 502 in axum

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
