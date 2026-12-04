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
source: enriched
---

# fix(auth): return generic error when oauth callback has no code

[#3629](https://github.com/macro-inc/macro/pull/3629), merged 2026-05-28.

## Symptom

An OAuth provider error redirect without a code produced an Axum deserialization error. This could occur during secondary-inbox sign-in.

## Root cause

The callback query structs in `authentication_service/src/api/oauth/oauth_redirect.rs` and `api/oauth2/mod.rs` required `code` before the handlers could process the request.

## Fix

Both callbacks accept an optional code and upstream error fields. The handlers return a generic HTTP 400 for a missing code and pass a present code into the existing grant path.

## How it was found

_not recorded_

## Prevention

`authentication_service/src/api/oauth/oauth_redirect/tests.rs` adds `it_should_deserialize_error_redirect_without_code`.

## Prior art

None found.
