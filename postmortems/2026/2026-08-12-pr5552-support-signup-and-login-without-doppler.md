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
source: backfilled
---

# fix(local): support signup and login without Doppler

[#5552](https://github.com/macro-inc/macro/pull/5552), merged 2026-08-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Local signup and login did not work with `run_local --no-doppler`.

The FusionAuth create-user webhook called Stripe with a stub key. The call
failed, and FusionAuth aborted the entire user creation. No account can sign
up.

The auth service returned a 500 error for the Gmail token when no `google_gmail`
identity provider exists. The email service turned that 500 into a hard login
failure. The app showed "Something went terribly wrong".

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
