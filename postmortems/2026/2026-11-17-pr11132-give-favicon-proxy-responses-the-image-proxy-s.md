---
pr: 11132
title: "fix(unfurl): give favicon proxy responses the image proxy's headers"
date: 2026-11-17
area: "unfurl"
crates:
  - "unfurl_service"
paths:
  - "services/unfurl_service/AGENTS.md"
  - "services/unfurl_service/src/api.rs"
  - "services/unfurl_service/src/api/proxy.rs"
severity: user-facing
source: backfilled
---

# fix(unfurl): give favicon proxy responses the image proxy's headers

[#11132](https://github.com/macro-inc/macro/pull/11132), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

The unfurl service's `/proxy` route, which serves link-preview favicons,
sends different response headers from the image proxy's `/proxy`. This
brings it in line: every response from the route gets the image proxy's
`X-Content-Type-Options` and `Content-Security-Policy`.

Favicons load through ``, which ignores both headers, so link
previews look the same.

## Fix

- `services/unfurl_service/src/api/proxy.rs`: a `map_response` layer on
  the proxy route adds `nosniff` and the image proxy's CSP to every
  response, errors included.
- `services/unfurl_service/src/api.rs`: a test checks both mounts
  (`/proxy` and the gateway's `/unfurl/proxy`).
- `services/unfurl_service/AGENTS.md`: notes the headers under Gotchas.

🤖 Created with Claude Opus 5.5 in [Claude Code](https://claude.com/claude-code).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
