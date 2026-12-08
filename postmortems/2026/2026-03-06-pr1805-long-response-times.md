---
pr: 1805
title: "fix: long response times"
date: 2026-03-06
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/Cargo.toml"
  - "rust/cloud-storage/macro_auth/src/middleware/decode_jwt.rs"
  - "rust/cloud-storage/macro_tower_layers/Cargo.toml"
  - "rust/cloud-storage/macro_tower_layers/src/lib.rs"
  - "rust/cloud-storage/macro_tower_layers/src/test.rs"
  - "rust/cloud-storage/notification_service/Cargo.toml"
  - "rust/cloud-storage/notification_service/src/api/mod.rs"
severity: user-facing
source: enriched
---

# fix: long response times

[#1805](https://github.com/macro-inc/macro/pull/1805), merged 2026-03-06.

## Symptom

Service requests had long response times.

## Root cause

_not recorded_

## Fix

`rust/cloud-storage/Cargo.toml` enables asynchronous Hickory DNS for Reqwest.
`macro_auth/src/middleware/decode_jwt.rs` caches the parsed API-token key in a
`OnceLock`, and `macro_tower_layers/src/lib.rs` starts a periodic task that warns when
the runtime polls it late. These changes remove two identified sources of runtime work
and add a signal for scheduler delays.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/macro_tower_layers/src/test.rs` tests tracing below, at, and above
the latency threshold. The PR also records coverage for the runtime starvation warning.

## Prior art

None found.
