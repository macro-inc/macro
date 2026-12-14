---
pr: 985
title: "fix(auth): refuse cookie socket handshakes from pages that are not Macro's"
date: 2026-12-11
area: "auth"
crates:
  - "macro_authorization_inbound"
  - "macro_cors"
  - "authentication_service"
  - "web"
paths:
  - "apps/web/scripts/local-dev-server.test.ts"
  - "apps/web/scripts/local-dev-server.ts"
  - "crates/platform/auth/macro_authorization/inbound/Cargo.toml"
  - "crates/platform/auth/macro_authorization/inbound/src/axum.rs"
  - "crates/platform/auth/macro_authorization/inbound/src/axum/macro_authorization.rs"
  - "crates/platform/auth/macro_authorization/inbound/src/axum/socket_origin.rs"
  - "crates/platform/auth/macro_authorization/inbound/src/axum/test.rs"
  - "crates/platform/http/macro_cors/src/lib.rs"
  - "crates/platform/http/macro_cors/src/test.rs"
  - "services/authentication_service/src/api/logout.rs"
severity: user-facing
source: written
---

# fix(auth): refuse cookie socket handshakes from pages that are not Macro's

[#985](https://github.com/macro-inc/macro-internal/pull/985).

## Symptom

A page on any other host the session cookie reaches (another `macro.com`
host in production, any site on dev, where the cookie is `SameSite=None`)
could open the connection gateway, document sync and GraphQL subscription
sockets as the signed-in user, and read and write over them.

## Root cause

All three handshakes authenticate through `authorize_request`, which accepts
the ambient session cookie and never reads `Origin`. Browsers send the cookie
with a WebSocket handshake and apply no CORS to it, so the services' CORS
allowlists never applied; only an edge rule refused foreign origins.

## Fix

`authorize_request` refuses, with 403, a WebSocket handshake whose credential
is the session cookie and whose `Origin` is neither one of Macro's own pages
(`macro_cors::is_app_origin`: the CORS web origins plus the three native
webview origins) nor the host the request was sent to. Handshakes with no
`Origin` (not a browser) and explicit tokens (query, bearer, API key) are
unchanged. Logout's forgery check now uses the same helpers. Since the
allowlist now guards sockets too, a same-host origin must be https (plain
http only on loopback), and a preview origin must be a
`*.preview.macro.com` host, not any host ending in those letters.

A local stack's Vite proxy sends the stack the page's own requests with no
`Origin`, as the hosted dev proxy already does: behind it the stack's host is
the proxy target, so a MagicDNS page would otherwise look foreign. Another
page's `Origin` passes through and is still refused.

## How it was found

Code reading while hardening the file hosts.

## Prevention

`macro_authorization_inbound` tests open cookie handshakes from file-host,
foreign and `null` origins (HTTP/1.1 and HTTP/2 forms) and expect 403, and
check that Macro's web and native origins, same-host pages, non-browser
clients and explicit tokens still connect. `macro_cors` tests pin the native
origins. `local-dev-server.test.ts` checks the local proxy drops only the
page's own `Origin`.

## Prior art

- [#13172](https://github.com/macro-inc/macro/pull/13172) postmortems/2026/2026-12-03-pr13172-stop-showing-a-signed-out-account-s-notifications.md: logout already refused cookie requests from foreign origins with this allowlist; sockets, which CORS never covers, did not.
- [#7243](https://github.com/macro-inc/macro/pull/7243) postmortems/2026/2026-10-05-pr7243-drop-origin-on-hosted-dev-proxy-requests-so-docs.md: an origin check upstream of a dev proxy 403'd HTTPS dev hosts until the proxy forwarded like a server-side client.
- [#11132](https://github.com/macro-inc/macro/pull/11132) postmortems/2026/2026-11-17-pr11132-give-favicon-proxy-responses-the-image-proxy-s.md: a guard written for one route has to be applied where every caller passes, not route by route.
