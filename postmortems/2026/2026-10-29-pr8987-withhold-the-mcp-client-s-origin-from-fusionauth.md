---
pr: 8987
title: "fix(mcp): withhold the MCP client's origin from FusionAuth on authorize"
date: 2026-10-29
area: "mcp"
crates:
  - "mcp_auth_proxy"
paths:
  - "services/mcp_auth_proxy/AGENTS.md"
  - "services/mcp_auth_proxy/README.md"
  - "services/mcp_auth_proxy/src/inbound/axum_router.rs"
  - "services/mcp_auth_proxy/src/inbound/axum_router/test.rs"
severity: user-facing
source: backfilled
---

# fix(mcp): withhold the MCP client's origin from FusionAuth on authorize

[#8987](https://github.com/macro-inc/macro/pull/8987), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

MCP sign-in from a client page on `http://127.0.0.1:6274` failed with
FusionAuth's `invalid_request: Invalid origin uri`. The broker's redirect
URI policy already accepts every loopback host on any port (RFC 8252 §7.3),
so the broker never rejected that client; FusionAuth did.

The client opens the broker's `/authorize`, which 307-redirects the browser to
FusionAuth. The browser carries the client page's `Referer` across that
redirect, and FusionAuth checks it against the application's authorized
origins. Each third-party client origin therefore had to be hand-added to
`infra/stacks/fusionauth-instance/origins.ts` (#5823, #7935, #8108), and an
origin missing from that list, such as `127.0.0.1:6274`, failed. The
`localhost` origin is not in the list either, so FusionAuth seems to exempt
`localhost` from the check without documenting it; this fix does not depend on
that.

## Fix

- `/authorize` sends its redirect with `Referrer-Policy: no-referrer`, so
  FusionAuth receives no client origin. Only the redirect URI policy decides
  which clients may sign in, and FusionAuth's origin list goes back to holding
  Macro's own apps.
- Router tests: `localhost`, `127.0.0.1` and `[::1]` on port 6274, plus a
  trusted HTTPS client, are all redirected upstream with the header. A loopback
  redirect the client did not register (`127.0.0.1` for a client registered on
  `localhost`) is refused. The existing test for an untrusted HTTPS host still
  passes.
- README section "Origin versus redirect URI", plus the policy for new
  third-party HTTPS clients. AGENTS.md gotcha: don't add MCP client hosts to
  the FusionAuth origins.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
