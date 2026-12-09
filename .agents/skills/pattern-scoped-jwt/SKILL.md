---
name: pattern-scoped-jwt
description: Give a program (a page, a code-mode run, a routine step) a credential to call Macro APIs as a person, held to less than that person's access. Use when adding a scoped Macro API token, a new signed claim or scope, or an internal route that issues one.
---

# Scoped Macro API JWTs

A program that calls Macro APIs for a person carries a Macro API token
(`macro_auth::macro_api_token`) signed for that person, narrowed by signed
claims. There is one token format and one signing key; add claims and scopes,
never a second credential.

## Sign

- Sign with `encode_macro_api_token` only where the key already lives: the
  authentication service and the harness signer
  (`agent_egress` `MacroApiTokenSigner`). Anyone else asks an
  `InternalOnly` route for a token; no new key, signer or deployment.
- The issuing route decides no access. Its caller checks the person's access
  to the source entity and picks the scope; the route signs only the scopes it
  allows, reads the subject's claims from MacroDB, and bounds the lifetime both
  ways (minutes; the client renews). Example:
  `services/authentication_service/src/domain/artifact_credentials.rs`.
- Narrow with a `SessionScope` signed in `agent_scope`
  (`agent_attribution` `src/scope.rs`). Give a new kind of program a scope of
  its own, even when it starts equal to an existing one, so later changes to
  one leave the other alone.

## Source versus target

- A source claim (`agent_id`, `routine_id`, `artifact_id`) says which program
  made the call: attribution, spans and loop protection. It never grants
  access.
- Each target API authorizes the token's subject as it would the person, with
  its own entity-access receipt (`cloud-storage-hexagonal-architecture` skill,
  `crates/entities/access/entity_access/AGENTS.md`). Never authorize a target
  by the source entity's id or the source's sharing.

## Confine

A new source claim updates every reader, so the token fails closed:

- `CredentialOrigin::ScopedMacroApiJwt` (`AccountHolderOrInternal` refuses it,
  so it mints no credential and changes no sign-in).
- `MacroUserAuthentication::attribution()` returns a non-`Person` variant, so
  `is_program_run` and `is_agent_run` refuse it on person-only routes;
  `request_is_program` and `agent_correlation` `propagate` count it as a
  program (`by_program()`).
- `SignedScope`: a source claim with no scope, or a scope this build doesn't
  know, allows only reads, so services deployed before the change stay safe.
- Checks that read claims directly, such as `mcp_auth_proxy_service`'s
  refusal of scoped tokens: grep `agent_scope.is_some()` and
  `routine_id.is_some()`.

## Test

Cover each refusal, not only the happy path: the issued token decodes with the
claims expected and no others; lifetimes out of bounds and unknown users are
refused; each scope's refused requests 403 over the SDK catalog
(`services/agent_harness_service/src/code_mode/test.rs`); person-only routes
and `AccountHolderOrInternal` refuse the token; an unscoped or unknown-scope
token reads only. Design: [agent activity
correlation](../../../docs/architecture/agent-activity-correlation.md),
[artifacts platform](../../../docs/design/artifacts-platform.md).
