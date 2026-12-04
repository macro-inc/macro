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
source: enriched
---

# fix(unfurl): give favicon proxy responses the image proxy's headers

[#11132](https://github.com/macro-inc/macro/pull/11132), merged 2026-11-17.

## Symptom

Unfurl favicon proxy responses lacked the safety headers used by the image proxy.

## Root cause

The unfurl `/proxy` route had no response layer applying those headers.

## Fix

Attach `sandbox_headers` in `services/unfurl_service/src/api/proxy.rs` to apply `X-Content-Type-Options` and the image proxy's content security policy to every response, including errors.

## How it was found

_not recorded_

## Prevention

`services/unfurl_service/src/api.rs` checks the headers on both route mounts.

## Prior art

None found.
