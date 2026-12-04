---
pr: 10749
title: "fix(computers): report an existing data volume as reused, not an error"
date: 2026-11-13
area: "computers"
crates:
  - "hosted_runtimes"
  - "incus_client"
  - "src"
paths:
  - "Cargo.lock"
  - "crates/hosted_runtimes/Cargo.toml"
  - "crates/hosted_runtimes/src/outbound/incus_fleet.rs"
  - "crates/hosted_runtimes/src/outbound/incus_fleet/test.rs"
  - "crates/hosted_runtimes/src/outbound/incus_fleet/test/wire.rs"
  - "crates/incus_client/AGENTS.md"
  - "crates/incus_client/Cargo.toml"
  - "crates/incus_client/src/client.rs"
  - "crates/incus_client/src/client/test/volumes.rs"
  - "crates/incus_client/src/lib.rs"
  - "crates/incus_client/src/model.rs"
  - "docs/architecture/macro-computers.md"
severity: user-facing
source: enriched
---

# fix(computers): report an existing data volume as reused, not an error

[#10749](https://github.com/macro-inc/macro/pull/10749), merged 2026-11-13.

## Symptom

Retrying computer creation could log an Incus volume error even though the volume was
reused and the actual failure occurred later.

## Root cause

 `IncusClient::create_block_volume` instrumented its result as an error before
`IncusFleet` recognized the duplicate-volume HTTP 409 and continued.

## Fix

`crates/incus_client/src/client.rs` maps the expected duplicate-name response to
`VolumeCreation::AlreadyExists`. `crates/hosted_runtimes/src/outbound/incus_fleet.rs`
consumes the typed outcome and can proceed with creation.

## How it was found

A retried creation logged the expected volume conflict ahead of the actual enrollment
issuance failure.

## Prevention

`crates/incus_client/src/client/test/volumes.rs` tests the conflict result.
`crates/hosted_runtimes/src/outbound/incus_fleet/test/wire.rs` tests reuse during
creation and destruction handling.

## Prior art

None found.
