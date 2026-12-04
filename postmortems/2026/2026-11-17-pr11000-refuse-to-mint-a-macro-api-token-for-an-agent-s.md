---
pr: 11000
title: "fix(auth): refuse to mint a Macro API token for an agent's program"
date: 2026-11-17
area: "auth"
crates:
  - "authentication_service"
  - "sdk"
paths:
  - "packages/sdk/README.md"
  - "packages/sdk/src/entities/api-keys/namespace.ts"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api/jwt/macro_api_token.rs"
  - "services/authentication_service/src/api/jwt/macro_api_token/test.rs"
severity: user-facing
source: enriched
---

# fix(auth): refuse to mint a Macro API token for an agent's program

[#11000](https://github.com/macro-inc/macro/pull/11000), merged 2026-11-17.

## Symptom

A code-mode run could receive an API token that outlived the run's credential.

## Root cause

The API token exchange did not reject program-run callers before minting ordinary API tokens.

## Fix

Apply `macro_authorization::is_program_run` in `macro_api_token.rs` before profile lookup and minting. Return 403 for program-run requests.

## How it was found

_not recorded_

## Prevention

The token handler tests cover rejection of program-run callers.

## Prior art

None found.
