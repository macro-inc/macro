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
source: enriched
---

# fix(webhook): check delivery addresses at connect time

[#10400](https://github.com/macro-inc/macro/pull/10400), merged 2026-11-12.

## Symptom

Webhook validation and delivery could connect to an address that had not passed their network policy check.

## Root cause

The HTTP client resolved destinations again after preflight, and separate address classifiers missed some nonpublic address forms.

## Fix

`blocked_address.rs` centralizes the address policy for validation and delivery. `outbound/address_guard.rs` applies it in the HTTP client's connect-time resolver.

## How it was found

_not recorded_

## Prevention

`crates/webhook/src/domain/blocked_address/test.rs`, `outbound/address_guard_test.rs`, `outbound/http_delivery_test.rs`, and `outbound/http_validator_test.rs` cover the shared policy and its enforcement.

## Prior art

None found.
