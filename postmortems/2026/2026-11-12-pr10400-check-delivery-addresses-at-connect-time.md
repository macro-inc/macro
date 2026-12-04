---
pr: 10400
title: "fix(webhook): check delivery addresses at connect time"
date: 2026-11-12
area: "webhook"
crates:
  - "webhook"
paths:
  - "crates/webhook/AGENTS.md"
  - "crates/webhook/README.md"
  - "crates/webhook/src/domain/blocked_address.rs"
  - "crates/webhook/src/domain/blocked_address/test.rs"
  - "crates/webhook/src/domain/mod.rs"
  - "crates/webhook/src/domain/service.rs"
  - "crates/webhook/src/domain/service/test.rs"
  - "crates/webhook/src/outbound.rs"
  - "crates/webhook/src/outbound/address_guard.rs"
  - "crates/webhook/src/outbound/address_guard_test.rs"
  - "crates/webhook/src/outbound/http_delivery.rs"
  - "crates/webhook/src/outbound/http_delivery_test.rs"
  - "crates/webhook/src/outbound/http_validator.rs"
  - "crates/webhook/src/outbound/http_validator_test.rs"
severity: user-facing
source: backfilled
---

# fix(webhook): check delivery addresses at connect time

[#10400](https://github.com/macro-inc/macro/pull/10400), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Webhook delivery and validation checked the endpoint's addresses with a
lookup before sending, but the HTTP client resolved the host again when
connecting, so the address it connected to was never checked. The address
classifier also accepted IPv6 forms that wrap an internal IPv4 address
(for example `::ffff:127.0.0.1`), and did not cover CGNAT, `0.0.0.0/8`
and several reserved ranges.

## Fix

```
validate/deliver ──► preflight lookup ──► user-facing error message
        │
        └─► reqwest client ──► BlockedAddressFilteringResolver ──► connect
              (no proxy,          drops blocked answers; fails
               no redirects)      when none remain
```

- `crates/webhook/src/domain/blocked_address.rs`: one classifier, used by
  create/patch validation, the preflight and the connect-time resolver
  (`outbound/address_guard.rs`); the service's older copy is removed. Mapped,
  NAT64 (`64:ff9b::/96`) and 6to4 IPv6 are judged by the embedded IPv4.
  It blocks private, loopback, link-local and metadata, CGNAT
  `100.64/10`, `0/8`, reserved, benchmarking, documentation, multicast,
  unique-local, site-local, Teredo and the whole of `::/16`.
- The validation/delivery client resolves through the filtering resolver
  and ignores system proxy settings. Redirects stay disabled.
- IP-literal hosts never reach a resolver; `validate_endpoint_url` checks
  them with the same classifier.
- The preflight stays, so users keep the config-time message, and uses
  the same injectable resolver. A connect-time block is reported as a
  retryable network failure.
- The local policy (`HttpAndHttps`, used only in `Environment::Local`)
  still allows HTTP and local addresses.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/webhook/src/outbound/address_guard_test.rs`
- `crates/webhook/src/outbound/http_delivery_test.rs`
- `crates/webhook/src/outbound/http_validator_test.rs`

## Prior art

_not recorded_
