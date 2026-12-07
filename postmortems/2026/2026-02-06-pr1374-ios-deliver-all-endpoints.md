---
pr: 1374
title: "fix(ios) deliver all endpoints"
date: 2026-02-06
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/notification/Cargo.toml"
  - "rust/cloud-storage/notification/src/domain/service/egress.rs"
  - "rust/cloud-storage/notification/src/domain/service/test.rs"
severity: user-facing
source: enriched
---

# fix(ios) deliver all endpoints

[#1374](https://github.com/macro-inc/macro/pull/1374), merged 2026-02-06.

## Symptom

An iOS push could miss devices listed after an endpoint that failed delivery.

## Root cause

`deliver_ios` in `notification/src/domain/service/egress.rs` applied `?` to each awaited send inside the device loop, so the first error ended delivery.

## Fix

`deliver_ios` collects a result for every endpoint. The egress service falls back only when all results fail and uses any successful delivery when deciding whether to remove the queue message.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/notification/src/domain/service/test.rs` adds `test_egress_ios_attempts_all_endpoints_even_if_some_fail` with a mock sender that records each attempted endpoint.

## Prior art

None found.
