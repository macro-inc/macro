---
pr: 9139
title: "fix(auth): allow Google's sign-in origin in FusionAuth"
date: 2026-10-29
area: "auth"
crates:
  - "authentication_service"
  - "mcp_auth_proxy"
paths:
  - "infra/stacks/fusionauth-instance/origins.ts"
  - "services/authentication_service/AGENTS.md"
  - "services/mcp_auth_proxy/README.md"
severity: internal
source: backfilled
---

# fix(auth): allow Google's sign-in origin in FusionAuth

[#9139](https://github.com/macro-inc/macro/pull/9139), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Some Google sign-ins end on the auth service's raw `{"message":"Sign-in failed. Please try again or contact support."}` page. FusionAuth sends the browser back to `/oauth/redirect` with no code and `error=invalid_request`, `error_reason=invalid_origin`, `error_description="Invalid origin uri https://accounts.google.com"`. When Google's sign-in pages hand the browser back to FusionAuth, FusionAuth reads `accounts.google.com` as the request origin. That origin isn't in the Macro application's authorized origins, so FusionAuth refuses the grant.

Reproduced on dev. The same `/oauth2/authorize` request goes on to Google with no `Referer` or with `Referer: https://dev.macro.com/`. With `Referer: https://accounts.google.com/` it comes straight back to `/oauth/redirect` with the error above.

In prod this happens every day: 20–100 times a day over the last 30 days. In the last 7 days, `/oauth/redirect` returned 400 for 150 requests and 200 for 1,814. The 400s are almost all this error. Users who retry keep failing, in every browser. The same failure has shown up on dev before.

## Fix

- `infra/stacks/fusionauth-instance/origins.ts`: add `https://accounts.google.com` to the origins every stack shares.
- FusionAuth also uses this list for framing. A login page requested from a listed origin is served without `X-Frame-Options: DENY`, so Google's own pages could frame it. No other effect is documented.
- Listing the origin was chosen over the other option, an empty list. An empty list lets every origin through.
- CI's Pulumi preview skips this stack, because it is deployed by hand, so I ran `pulumi preview` against dev and prod.
  - On both, the only change to the Macro application is `authorizedOriginUrls` gaining this one origin.
  - The prod preview also lists an update to `system-config` that changes no fields. It comes from existing drift, not this change.
- Docs:
  - The authentication service `AGENTS.md` now says how to read a `missing_code` / `invalid_origin` failure.
  - The MCP auth proxy README now says the origin list includes Google's sign-in pages.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
