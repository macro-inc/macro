---
pr: 7720
title: "fix(link): sign link state"
date: 2026-10-07
area: "link"
crates:
  - "authentication_service"
  - "fusionauth"
  - "github"
paths:
  - "Cargo.lock"
  - "crates/fusionauth/src/microsoft.rs"
  - "crates/fusionauth/src/microsoft/oauth.rs"
  - "crates/fusionauth/src/microsoft/test.rs"
  - "crates/github/src/domain/ports/link.rs"
  - "crates/github/src/domain/service/link.rs"
  - "crates/github/src/domain/service/link_test.rs"
  - "crates/github/src/outbound/github_oauth_client.rs"
  - "docs/RUNNING_LOCALLY.md"
  - "services/authentication_service/Cargo.toml"
  - "services/authentication_service/src/account_link_state.rs"
  - "services/authentication_service/src/account_link_state/test.rs"
  - "services/authentication_service/src/api/context.rs"
  - "services/authentication_service/src/api/link/github.rs"
  - "services/authentication_service/src/api/link/gmail.rs"
  - "services/authentication_service/src/api/link/outlook.rs"
  - "services/authentication_service/src/api/oauth2.rs"
  - "services/authentication_service/src/api/oauth2/test.rs"
  - "services/authentication_service/src/config.rs"
  - "services/authentication_service/src/config/test.rs"
  - "services/authentication_service/src/doppler_config.rs"
  - "services/authentication_service/src/lib.rs"
  - "services/authentication_service/src/server.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env/test.rs"
severity: user-facing
source: enriched
---

# fix(link): sign link state

[#7720](https://github.com/macro-inc/macro/pull/7720), merged 2026-10-07.

## Symptom

_not recorded_

## Root cause

The account-link provider adapters serialized state as plain JSON without the signed and expiring representation introduced by the fix.

## Fix

`authentication_service/src/account_link_state.rs` adds signed, expiring state for account linking. The provider authorization URL helpers now take an already-encoded opaque state string for the callback.

## How it was found

_not recorded_

## Prevention

The diff adds tests in `services/authentication_service/src/account_link_state/test.rs` and updates `services/authentication_service/src/api/oauth2/test.rs` and the provider link tests.

## Prior art

None found.
