---
pr: 10412
title: "fix(unfurl): harden outbound address checks"
date: 2026-11-12
area: "unfurl"
crates:
  - "unfurl"
  - "unfurl_service"
paths:
  - "crates/unfurl/src/outbound/http_safety.rs"
  - "crates/unfurl/src/outbound/reqwest_fetcher.rs"
  - "crates/unfurl/src/outbound/resolver.rs"
  - "services/unfurl_service/src/http_safety.rs"
  - "services/unfurl_service/src/http_safety/resolver.rs"
  - "services/unfurl_service/src/http_safety/test.rs"
severity: user-facing
source: enriched
---

# fix(unfurl): harden outbound address checks

[#10412](https://github.com/macro-inc/macro/pull/10412), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

The outbound address checks for previews and company metadata omitted some non-public addresses and did not account for system proxy routing.

## Fix

`crates/unfurl` and `services/unfurl_service` align their address policy with the email image fetcher and check embedded IPv4 addresses. Both fetch clients disable system proxies so connections use the checked path.

## How it was found

_not recorded_

## Prevention

`services/unfurl_service/src/http_safety/test.rs` updates outbound address policy coverage.

## Prior art

- [#5708](https://github.com/macro-inc/macro/pull/5708): Earlier unfurl outbound request protection.
- [#10401](https://github.com/macro-inc/macro/pull/10401): Established the email image fetcher's address policy reused here.
