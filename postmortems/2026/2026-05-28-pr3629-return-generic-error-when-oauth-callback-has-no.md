---
pr: 3629
title: "fix(auth): return generic error when oauth callback has no code"
date: 2026-05-28
area: "auth"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/oauth/oauth_redirect.rs"
  - "rust/cloud-storage/authentication_service/src/api/oauth/oauth_redirect/tests.rs"
  - "rust/cloud-storage/authentication_service/src/api/oauth2/mod.rs"
severity: user-facing
source: backfilled
---

# fix(auth): return generic error when oauth callback has no code

[#3629](https://github.com/macro-inc/macro/pull/3629), merged 2026-05-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Return a generic 400 instead of an axum deserialization error when the OAuth callbacks receive an `error=...` redirect with no `code`. FA's reconcile lambda throws on secondary-inbox sign-ins, which is the case that ships this code through this path today.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/authentication_service/src/api/oauth/oauth_redirect/tests.rs`

## Prior art

_not recorded_
