---
pr: 8411
title: "fix(auth): stop answering 500 for Gmail links of deleted FusionAuth users"
date: 2026-10-22
area: "auth"
crates:
  - "authentication_service"
paths:
  - "Cargo.lock"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/Cargo.toml"
  - "services/authentication_service/src/api/internal.rs"
  - "services/authentication_service/src/api/internal/fusionauth_fixture.rs"
  - "services/authentication_service/src/api/internal/google_access_token.rs"
  - "services/authentication_service/src/api/internal/google_access_token/test.rs"
  - "services/authentication_service/src/api/internal/remove_link.rs"
  - "services/authentication_service/src/api/internal/remove_link/test.rs"
severity: user-facing
source: enriched
---

# fix(auth): stop answering 500 for Gmail links of deleted FusionAuth users

[#8411](https://github.com/macro-inc/macro/pull/8411), merged 2026-10-22.

## Symptom

Internal Gmail access-token and unlink requests returned 500 for a deleted link owner. The email service retried the token lookup as a transient failure.

## Root cause

The identity provider returned an invalid-user response, and the routes did not treat the client's `UserDoesNotExist` outcome as an absent link.

## Fix

`google_access_token.rs` returns 404 when the deleted owner has no grant. `remove_link.rs` treats that case as an already-completed removal and returns success.

## How it was found

Production logs tied 218 invalid-user responses to the token and unlink routes.

## Prevention

`services/authentication_service/src/api/internal/google_access_token/test.rs` and `services/authentication_service/src/api/internal/remove_link/test.rs` cover deleted owners using the provider fixture.

## Prior art

- [#8359](https://github.com/macro-inc/macro/pull/8359): Added the provider client's typed deleted-user error.
