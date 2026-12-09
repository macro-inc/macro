---
pr: 5552
title: "fix(local): support signup and login without Doppler"
date: 2026-08-12
area: "local"
crates:
  - "authentication_service"
paths:
  - ".gitignore"
  - "CONTRIBUTING.md"
  - "README.md"
  - "docs/RUNNING_LOCALLY.md"
  - "services/authentication_service/src/api/internal/google_access_token.rs"
  - "services/authentication_service/src/service/user/create_user.rs"
  - "services/authentication_service/src/service/user/create_user/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/env_layer.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env/test.rs"
severity: user-facing
source: enriched
---

# fix(local): support signup and login without Doppler

[#5552](https://github.com/macro-inc/macro/pull/5552), merged 2026-08-12.

## Symptom

Local signup and login failed in a stack started without Doppler. Signup aborted and
login could show a generic error.

## Root cause

The create-user webhook invoked Stripe with the local stub credential and propagated the
failure. The Gmail token endpoint also returned HTTP 500 when the local identity
provider was absent, which the email service treated as fatal.

## Fix

`services/authentication_service/src/service/user/create_user.rs` substitutes a
deterministic placeholder customer ID for local signup.
`src/api/internal/google_access_token.rs` returns HTTP 404 for an absent provider so
login can continue without a Gmail grant. `docs/RUNNING_LOCALLY.md` updates setup and
port-conflict instructions.

## How it was found

A teammate hit both failures while setting up and using the local stack without Doppler.

## Prevention

`services/authentication_service/src/service/user/create_user/test.rs` adds local signup
coverage. `tooling/xtask/crates/xtask_local/src/local/local_env/test.rs` also changes
local environment tests.

## Prior art

None found.
