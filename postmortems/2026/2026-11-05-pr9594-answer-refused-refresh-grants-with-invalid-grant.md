---
pr: 9594
title: "fix(mcp): answer refused refresh grants with invalid_grant, not 502"
date: 2026-11-05
area: "mcp"
crates:
  - "fusionauth"
  - "mcp_auth_proxy"
paths:
  - "Cargo.lock"
  - "crates/fusionauth/AGENTS.md"
  - "crates/fusionauth/Cargo.toml"
  - "crates/fusionauth/src/apple.rs"
  - "crates/fusionauth/src/error.rs"
  - "crates/fusionauth/src/identity_provider.rs"
  - "crates/fusionauth/src/jwt.rs"
  - "crates/fusionauth/src/jwt/revoke.rs"
  - "crates/fusionauth/src/jwt/test.rs"
  - "crates/fusionauth/src/oauth.rs"
  - "crates/fusionauth/src/oauth/test.rs"
  - "crates/fusionauth/src/passwordless.rs"
  - "crates/fusionauth/src/user.rs"
  - "deny.toml"
  - "services/mcp_auth_proxy/AGENTS.md"
  - "services/mcp_auth_proxy/Cargo.toml"
  - "services/mcp_auth_proxy/README.md"
  - "services/mcp_auth_proxy/src/domain/ports.rs"
  - "services/mcp_auth_proxy/src/domain/service.rs"
  - "services/mcp_auth_proxy/src/domain/service/test.rs"
  - "services/mcp_auth_proxy/src/inbound/axum_router.rs"
  - "services/mcp_auth_proxy/src/inbound/axum_router/test.rs"
  - "services/mcp_auth_proxy/src/outbound/fusionauth.rs"
  - "services/mcp_auth_proxy/src/outbound/fusionauth/test.rs"
  - "services/mcp_auth_proxy/src/test_support.rs"
severity: user-facing
source: backfilled
---

# fix(mcp): answer refused refresh grants with invalid_grant, not 502

[#9594](https://github.com/macro-inc/macro/pull/9594), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Alert 643 fired on `agent-harness-service` HTTP 5xx: `POST /token` was failing with 502 and logging only "upstream refresh token exchange failed: an unknown error occurred".

FusionAuth answers a refresh token it no longer holds with `400 invalid_grant` (`error_reason: refresh_token_not_found`). The `fusionauth` client folded that into `Generic`, so the broker lost the reason and replied 502. MCP clients treat a 502 as transient and keep retrying the same dead token, so a few unusable grants kept the error rate up. The failures started before the revocation and Postgres-store changes, so neither is the cause.

While tracing this I found more problems:
- Several `#[tracing::instrument]` spans in `fusionauth` recorded credentials as span fields, which go to the logs: refresh tokens, codes and verification ids, the random password on `create_user`, and the login code, API key and returned tokens on the passwordless completion span.
- The upstream half of `/revoke` sent a form body to `DELETE /api/jwt/refresh`. FusionAuth refuses that with `[InvalidContentType]` and leaves the token valid, so upstream revocation never succeeded. The API docs describe a form body, but the server only accepts JSON.

## Fix

- **`fusionauth`**
  - The OAuth2 token endpoint turns an RFC 6749 error body on 400/401 into `OAuth2TokenRefused(OAuth2TokenError)`, keeping `error`, `error_reason` and `error_description`, and logs them without the token. `is_invalid_grant()` is true for `invalid_grant` and for a dead authorization code, which FusionAuth reports as `invalid_request` with the reason `auth_code_not_found`.
  - Credentials are skipped in `instrument` span fields: codes, refresh/access/id tokens, verification ids, the user passed to `create_user`, and everything on the passwordless completion span, which no longer records its return value.
  - Refresh token revocation now sends a JSON body.
- **`mcp_auth_proxy`**
  - Upstream grants fail with a new `UpstreamGrantError`: `InvalidGrant`, `Unavailable { retry_after }` or `Failed`.
  - The service logs the upstream error with client and grant ids: a warning for `InvalidGrant`, an error otherwise.
  - `/token` answers in RFC 6749 section 5.2 JSON with `Cache-Control: no-store`:

    | Failure | Response |
    | --- | --- |
    | Broker-side refusals (unbound token, another client's grant, revoked grant, bad code or PKCE) | `400 invalid_grant` (same status as before, now JSON) |
    | FusionAuth refused the grant | `400 invalid_grant` (was 502) |
    | FusionAuth outage or throttling | `503 temporarily_unavailable`, with `Retry-After` from a 429 |
    | Any other upstream fault | `502 server_error` |
    | Missing parameters, or a body that is not a form | `400 invalid_request` |

  - The OAuth callback gives a refused code `400`, an outage `503`, and other faults `502`.
- Tests cover each error path:
  - the FusionAuth error parsing, using the bodies a real FusionAuth returns, including a test that the refresh token never appears in logs
  - the adapter mapping
  - the service refresh and callback failures
  - the HTTP responses
- `deny.toml` allows `tracing-subscriber` in `fusionauth` as a dev-dependency only, for the log leak test.
- README "Token endpoint errors" and both `AGENTS.md` files document the mapping and the gotchas.

No database queries or migrations change, so no benchmarks were needed.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `services/mcp_auth_proxy/src/test_support.rs`

## Prior art

_not recorded_
