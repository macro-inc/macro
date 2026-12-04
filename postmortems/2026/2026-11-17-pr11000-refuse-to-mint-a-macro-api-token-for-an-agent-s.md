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
source: backfilled
---

# fix(auth): refuse to mint a Macro API token for an agent's program

[#11000](https://github.com/macro-inc/macro/pull/11000), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

`GET /jwt/macro_api_token` re-signs the caller's claims into a token that lives `MACRO_API_TOKEN_EXPIRY_SECONDS` (an hour). A code-mode program could trade its minute-long run credential for that token and return it to the model. The program could then keep using the token after the run ends, with the session correlation dropped.

## Fix

- The route refuses `macro_authorization::is_program_run` (#10941) with 403: a credential signed for an agent or a routine run, or `x-macro-code-execution`.
  - The refusal runs before the profile lookup and the mint.
  - The message points the model to the run's own credential, or to a key the user creates in Macro's settings.
- A person's session or API key exchanges as before. A reviewer checked every caller: the web app, SDK examples and bench scripts all send a person's credential.
- The handler span is now `skip_all`, so request headers (bearer, cookies) and the queried email are never recorded.
- The SDK `tokenForEmail` doc, the SDK README and the service's `AGENTS.md` describe the refusal. The 403 is not added to the OpenAPI responses. That keeps the committed specs unchanged, as other `AccountHolderOrInternal` routes already return undocumented 403s.

Red/green: `a_programs_credential_cannot_mint_a_longer_lived_token` failed on main, where the program was admitted and got 500 from the unreachable database. It passes with this change. The person case still reaches the profile lookup.

Related, not in this PR:
- `POST /user-api-keys` would hand a program a never-expiring key. #10957 refuses it.
- Gaps found in review:
  - `POST /user/agent_setup` returns a new key to an agent account's own program before setup completes.
  - A program could chain the credential-less passwordless sign-in with reading the user's inbox to get a refresh token.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
