---
pr: 5708
title: "fix(unfurl): prevent ssrf"
date: 2026-08-18
area: "unfurl"
crates:
  - "unfurl_service"
paths:
  - "services/unfurl_service/src/api/context.rs"
  - "services/unfurl_service/src/api/mod.rs"
  - "services/unfurl_service/src/api/proxy/mod.rs"
  - "services/unfurl_service/src/api/proxy/test.rs"
  - "services/unfurl_service/src/api/unfurl/get_unfurl.rs"
  - "services/unfurl_service/src/http_safety/mod.rs"
  - "services/unfurl_service/src/http_safety/resolver.rs"
  - "services/unfurl_service/src/http_safety/test.rs"
  - "services/unfurl_service/src/main.rs"
  - "services/unfurl_service/src/unfurl/mod.rs"
severity: user-facing
source: enriched
---

# fix(unfurl): prevent ssrf

[#5708](https://github.com/macro-inc/macro/pull/5708), merged 2026-08-18.

## Symptom

_not recorded_

## Root cause

The unfurl and proxy handlers used a general-purpose HTTP client without the shared destination controls added by the patch.

## Fix

`SsrfSafeHttpClient` in `http_safety/mod.rs` applies destination restrictions and disables automatic redirects. Unfurl and proxy enforce checks while following redirects, and the proxy limits forwarded headers.

## How it was found

_not recorded_

## Prevention

`services/unfurl_service/src/api/proxy/test.rs` covers header allowlists, valid relative redirects, and rejection of private destinations.

## Prior art

None found.
