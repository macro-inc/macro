# fusionauth

Typed FusionAuth API client for identity-provider login, users, JWTs and
password flows. Macro's own sessions, cookies and routes belong to
`authentication_service`. Google and Microsoft hosts come from
`macro_service_urls`, so a local stack can point them at
`crates/testing/gmail_emulator` and `crates/testing/outlook_emulator`; Microsoft ID tokens are
still accepted only from Microsoft's issuer, which the emulator's carry.

## Gotchas

- Map request failures with `.map_err(FusionAuthClientError::transport)` and
  undocumented statuses with `FusionAuthClientError::unexpected_response` (or
  `unexpected` after reading the body); they become `Upstream` 502/503 via
  `crates/platform/http/upstream_error`, while a hand-written `Generic` becomes a 500.
  `just check` enforces this (`rust-fusionauth-classify-transport`).
- Calls to Google or Microsoft name the provider:
  `FusionAuthClientError::provider_transport("Google", e)`.
- `#[tracing::instrument]` records every unskipped argument, and span fields
  reach the logs: skip codes, tokens and other credentials by name. Never log
  identity-provider link tokens.
- The OAuth2 token endpoint turns an RFC 6749 error body on 400/401 into
  `OAuth2TokenRefused`; `is_invalid_grant()` tells a dead code or refresh
  token from an outage. A dead refresh token is `invalid_grant`, but a dead
  code is `invalid_request` with reason `auth_code_not_found`.
- `DELETE /api/jwt/refresh` takes its token as a JSON body; a form body is
  refused with `[InvalidContentType]`.
- An SSO session (the `fusionauth.sso` cookie) is a refresh token with no
  `applicationId`. Revoking it by id (`end_sso_sessions`) makes the next
  `/oauth2/authorize` ask for sign-in again, `idp_hint` included, and leaves
  application refresh tokens working (checked against 1.69.4).
- Link lookup and unlink map HTTP 400 `userId` / `[invalid]userId` errors to
  `UserDoesNotExist`; every other failure stays an error.
- Bound identity-provider link lookup, creation and deletion to thirty
  seconds, including body reads: callers may hold account locks.
- New endpoints get a `wiremock` test beside them (pattern:
  `src/user/test.rs`).
