---
pr: 870
title: "fix(mcp): sign in only existing accounts at the MCP email form"
date: 2026-12-11
area: "mcp"
crates:
  - "mcp_auth_proxy"
  - "authentication_service"
  - "shared_types"
paths:
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/passwordlessRequest.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "crates/types/models/shared_types/src/authentication/login/request.rs"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
  - "postmortems/2026/2026-12-11-pr870-sign-in-only-existing-accounts-at-the-mcp-email-form.md"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api/context.rs"
  - "services/authentication_service/src/api/login/passwordless.rs"
  - "services/authentication_service/src/api/login/passwordless/test.rs"
  - "services/authentication_service/src/api/oauth/passwordless_callback.rs"
  - "services/authentication_service/src/api/oauth/passwordless_callback/test.rs"
  - "services/authentication_service/src/server.rs"
  - "services/authentication_service/src/service/user/email_code_signup.rs"
  - "services/authentication_service/src/service/user/email_code_signup_ceiling.rs"
  - "services/mcp_auth_proxy_service/README.md"
  - "services/mcp_auth_proxy_service/src/domain/models.rs"
  - "services/mcp_auth_proxy_service/src/domain/ports.rs"
  - "services/mcp_auth_proxy_service/src/domain/service.rs"
  - "services/mcp_auth_proxy_service/src/inbound/axum_router/test.rs"
  - "services/mcp_auth_proxy_service/src/outbound/email_sign_in.rs"
  - "services/mcp_auth_proxy_service/src/outbound/email_sign_in/test.rs"
  - "services/mcp_auth_proxy_service/templates/broker_page.css"
  - "services/mcp_auth_proxy_service/templates/email_sign_in.html"
severity: user-facing
source: written
---

# fix(mcp): sign in only existing accounts at the MCP email form

[#870](https://github.com/macro-inc/macro-internal/pull/870).

## Symptom

The MCP broker's email form created a Macro account for, and emailed a code
to, any address a caller typed. With the per-caller budgets of #663, one
network could still do this for a few addresses every ten minutes, and a
caller with many networks for many more. The service-wide ceiling on new
email-code sign-ups of #668 bounds the total, but a caller filling it from
the form also stops real people signing up by email in the app until it
clears. So the form could not stay open to people signing in with email from
an MCP client.

## Root cause

The form reused the app's signup-or-sign-in endpoint, `POST
/login/passwordless`, which creates an account for an unknown address before
any code is used. That suits the app, where the edge in front of the endpoint
sees and limits each caller. The broker calls it server to server, so neither
the edge nor the endpoint sees the caller, and nothing at the form needs to
create an account: an MCP client is connected by someone who already uses
Macro, or who can sign up with Google.

## Fix

`PasswordlessRequest` gains `existing_account_only`. With it, the
authentication service answers 200 at once, after the address, single
sign-on and blocked-address checks, and looks up the account and emails its
code in a background task that shutdown waits for, so neither the answer nor
its timing says whether the address has an account. It never creates one,
so it never counts toward the sign-up ceiling either. The redeem endpoint now
gives one answer for "no code pending" and "wrong code", which would
otherwise tell the two apart. The broker always sets the flag, and its form
says it is for existing accounts and that a code went out only if the address
has one.

## How it was found

A security review of the MCP email form after #663.

## Prevention

`passwordless/test.rs` in the authentication service checks that an address
without an account gets nothing created or sent, that a failed lookup sends
nothing, and that an existing account gets a code it can redeem.
`email_sign_in/test.rs` fails if the broker stops sending
`existing_account_only: true`, and `axum_router/test.rs` if the code page
says a code was sent without "if it has an account".
`passwordless_callback/test.rs` fails if a missing code
and a wrong one get different answers. The handler itself has no test (its
`ApiContext` has no test double), so nothing fails if it stops taking the
sign-in-only branch or takes it after the account lookup; a comment at the
branch says why it must come first.

## Prior art

- [#663](https://github.com/macro-inc/macro-internal/pull/663) postmortems/2026/2026-12-10-pr663-count-each-caller-s-mcp-sign-in-codes-and-serve-the-broker-once.md: counted each caller's code requests at the form. It limits how fast a caller can create accounts there; this removes account creation from the form.
- [#668](https://github.com/macro-inc/macro-internal/pull/668) postmortems/2026/2026-12-10-pr668-cap-new-email-code-sign-ups-across-the-service.md: capped new email-code sign-ups across the service. The form's sign-ups counted toward it; a sign-in-only request is answered before it and never does.
- [#14906](https://github.com/macro-inc/macro/pull/14906) postmortems/2026/2026-12-08-pr14906-count-and-check-login-codes-under-one-address.md: the authentication service's per-address code limits, which still apply.
- [#11303](https://github.com/macro-inc/macro/pull/11303) postmortems/2026/2026-11-18-pr11303-join-a-domain-team-and-count-a-referral-once-the.md: kept an account created by `POST /login/passwordless` from being granted anything before its first code is used; the account itself was still created.
- [#9874](https://github.com/macro-inc/macro/pull/9874) added the broker's email form on the app's signup-or-sign-in endpoint.
