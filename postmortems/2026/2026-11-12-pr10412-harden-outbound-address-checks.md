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
source: backfilled
---

# fix(unfurl): harden outbound address checks

[#10412](https://github.com/macro-inc/macro/pull/10412), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

The unfurl fetchers (link previews and company metadata lookups) refused only RFC1918, loopback, link-local and a few IPv6 ranges. Other non-public IPv4 ranges, and IPv6 addresses that carry an IPv4 address, were not refused. A system proxy setting would also route requests around the connect-time address check.

## Fix

- Both copies of the address check, `crates/unfurl` and `services/unfurl_service`, use the same ranges as the email image fetcher in #10401. For IPv4 that adds 0/8, 100.64/10, 192.0.0/24, 198.18/15, documentation, multicast and reserved. For IPv6, only global unicast `2000::/3` is public, minus Teredo (`2001::/32`) and documentation (`2001:db8::/32`, `3fff::/20`).
- IPv4-mapped, NAT64 (`64:ff9b::/96`), IPv4-compatible and 6to4 addresses are judged as the IPv4 address they carry.
- Both HTTP clients ignore system proxy settings.
- Links to Tailscale and other CGNAT (100.64/10) hosts no longer unfurl.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
