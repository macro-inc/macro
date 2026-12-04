---
pr: 11062
title: "fix(auth): read a request's credential once for authentication and scope"
date: 2026-11-17
area: "auth"
crates:
  - "agent_correlation"
  - "bots"
  - "documents"
  - "image_proxy_service"
  - "macro_auth"
  - "macro_authorization"
paths:
  - "Cargo.lock"
  - "crates/agent_correlation/AGENTS.md"
  - "crates/agent_correlation/Cargo.toml"
  - "crates/agent_correlation/src/domain.rs"
  - "crates/agent_correlation/src/inbound.rs"
  - "crates/agent_correlation/src/inbound/test.rs"
  - "crates/bots/src/inbound/channel_webhook_router/tests.rs"
  - "crates/documents/src/inbound/axum_router/tests.rs"
  - "crates/macro_auth/AGENTS.md"
  - "crates/macro_auth/Cargo.toml"
  - "crates/macro_auth/src/credential.rs"
  - "crates/macro_auth/src/credential/test.rs"
  - "crates/macro_auth/src/headers.rs"
  - "crates/macro_auth/src/lib.rs"
  - "crates/macro_authorization/AGENTS.md"
  - "crates/macro_authorization/src/inbound/axum/bot.rs"
  - "crates/macro_authorization/src/inbound/axum/harness.rs"
  - "crates/macro_authorization/src/inbound/axum/internal.rs"
  - "crates/macro_authorization/src/inbound/axum/macro_authorization.rs"
  - "crates/macro_authorization/src/inbound/axum/test.rs"
  - "crates/macro_authorization/src/inbound/axum/user.rs"
  - "crates/macro_authorization/src/inbound/axum/user/test.rs"
  - "crates/macro_authorization/src/inbound/axum/user_api_key.rs"
  - "services/image_proxy_service/src/api/test.rs"
severity: user-facing
source: backfilled
---

# fix(auth): read a request's credential once for authentication and scope

[#11062](https://github.com/macro-inc/macro/pull/11062), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Authentication (`macro_authorization`) and the agent scope check (`agent_correlation`) each picked a request's credential themselves, and could pick different ones:
- The scope check decoded query keys, so a percent-encoded `macro%2Dapi%2Dtoken` key was the query credential to it.
- Authentication compared the raw key, didn't see that query credential, and fell back to the ambient cookie.

A program holding a scoped credential (a suggestion generation, or a run that sends nothing) could put its token in the cookie and add `?macro%2Dapi%2Dtoken=junk`. The request was then authenticated as the scoped token but scope-checked as carrying no token, which stepped around every service's scope check.

## Fix

This is PR 0 of the program route-policy design, adjusted for how first-party clients really send credentials.

- **One parser.** A request is parsed once, and authentication, the scope check and `AccessTokenExtractor` all read that one parse. The parse names the credential the request authenticates with and every user token it carries.
- **Authentication** keeps its precedence: a `macro-api-token` query parameter, then a bearer, then the access-token cookie.
- **The scope check** verifies every user token the request carries. The request must be inside every scope any verified token signs or is stored with, and handlers see the narrowest. Sending an unscoped token beside a scoped one gains nothing; tokens that don't verify (expired, or other bearers such as booking or call tokens) carry no scope.
- **Refused with 400:**
  - verified tokens of different users (`conflicting_credentials`);
  - explicit credentials of different kinds, as before (`conflicting_credentials`);
  - an unreadable query (`unreadable_query`).

It is enforced with no flag.

**Why not refuse every differing credential.** First-party clients send the cookie beside a different bearer today, so refusing them would sign real users out:
- **Native apps** (Tauri iOS, Android and desktop, and the macOS CEF build) ignore `fetch`'s `credentials`. `tauri-plugin-http`'s cookie jar adds the session cookie to every service request (`apps/web/src/lib/core/util/platformFetch.ts:63-95`, `tauri/src-tauri/src/lib.rs:647-657`). So guest call chat and `leaveMeeting` (a call-token bearer to DSS) and booking receipts (a booking-token bearer) carry a different bearer beside the cookie when the user is signed in.
- **Bearer mode** (`ENABLE_BEARER_TOKEN_AUTH`, on in Playwright and the native runner) sends a `macro-api-token`, a different JWT, beside the cookie on native and through the dev proxy, WebSockets included.
- **The web app's token exchange.** `/jwt/refresh` and `/jwt/macro_api_token` (`service-auth/client.ts:446-455`, `:568-580`) send `credentials: 'include'` with a bearer from localStorage. That token is stale by construction: cookie refresh never updates it, and SSO never sets it.

In the default production configuration, the web app sends only its cookie. The SDK, muppet, harnessd, the MCP workers and the Rust service clients never send a cookie. Prod server spans record no request headers, so Datadog can't count the mixed requests; the client code above is the evidence.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/bots/src/inbound/channel_webhook_router/tests.rs`
- `crates/documents/src/inbound/axum_router/tests.rs`

## Prior art

_not recorded_
