---
pr: 11015
title: "fix(auth): refuse the email sign-in to an agent's program"
date: 2026-11-17
area: "auth"
crates:
  - "authentication_service"
  - "code_execution"
  - "macro_authorization"
  - "mcp_auth_proxy"
paths:
  - "crates/code_execution/AGENTS.md"
  - "crates/macro_authorization/AGENTS.md"
  - "crates/macro_authorization/src/inbound.rs"
  - "crates/macro_authorization/src/inbound/axum.rs"
  - "crates/macro_authorization/src/inbound/axum/program.rs"
  - "crates/macro_authorization/src/lib.rs"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api/login.rs"
  - "services/authentication_service/src/api/middleware/mod.rs"
  - "services/authentication_service/src/api/middleware/refuse_program_sign_in.rs"
  - "services/authentication_service/src/api/middleware/refuse_program_sign_in/test.rs"
  - "services/authentication_service/src/api/oauth.rs"
  - "services/mcp_auth_proxy/AGENTS.md"
  - "services/mcp_auth_proxy/src/inbound/axum_router.rs"
  - "services/mcp_auth_proxy/src/inbound/axum_router/test.rs"
severity: user-facing
source: backfilled
---

# fix(auth): refuse the email sign-in to an agent's program

[#11015](https://github.com/macro-inc/macro/pull/11015), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

A code-mode program could take over its user's account:
1. Start a passwordless sign-in for the user.
2. Read the six-digit code from the user's inbox through the SDK.
3. Finish the sign-in.

It would then hold the user's session. Through the MCP auth proxy's email sign-in, it would instead hold an MCP grant for the account.

## Fix

- `POST /login/passwordless` and `GET /oauth/passwordless/{code}` refuse a program with 403 (`middleware::refuse_program_sign_in`). The refusal runs before the rate limiter, the code send and the code exchange.
  - These routes take no credential. Inside the sandbox, the runtime's `fetch` sets `x-macro-code-execution` on every request to an SDK origin, and that header is the guard.
  - A sent credential signed for an agent or a routine run (`is_program_run`) is refused too. A program outside the sandbox can simply send no credential, so this half is a backstop, not the protection.
  - A credential that does not verify counts as none: a stale cookie, a bad query token, or a user API key whose lookup fails. So a person with a stale session still signs in.
- The MCP auth proxy refuses the header on every OAuth broker route: authorize, consent, email sign-in, callback, register, token and revoke. It shares the gateway origin in dev and prod. `/health` and the `/mcp` transport are unaffected.
- Both answer with `macro_authorization::PROGRAM_SIGN_IN_REFUSAL`, which tells the model to have the user sign in themselves.
- Other sign-in paths were checked:
  - Password, Apple, SSO and provider callbacks need a password, a provider or a browser.
  - Session codes and refresh need a refresh token.
  - The account-merge and email-verification routers are not mounted.
  - FusionAuth and the web app origin are not in the sandbox's network allowlist.

Red/green: both new tests failed before the fix. The auth guard admitted programs (200 instead of 403), and the broker redirected a program into the flow (307). Both pass with this change, and all 160 `mcp_auth_proxy` lib tests pass.

Related, not in this PR:
- Keeping Macro's sign-in codes out of programs' inbox reads is a separate PR. That closes the outside-the-sandbox case.
- A program minting a personal API key is covered by #10957.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
