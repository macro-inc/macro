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
source: backfilled
---

# fix(computers): report an existing data volume as reused, not an error

[#10749](https://github.com/macro-inc/macro/pull/10749), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

When a computer's Create effect fails after the data volume was made (for example, enrollment issuance failed), the effect is retried. Every retry logged Incus's `409 Volume by that name already exists` for `mc-<id>-data` as an error, so the retries looked as if they were failing at Incus.

They were not. incusd 7.0.1 answers a duplicate name in `storagePoolVolumesPost` with a synchronous HTTP 409 envelope, incus_client maps that to `IncusError::Rejected { status: 409 }` (there was already a wiremock test for this), and the fleet's `volume_exists` check matched it and moved on. The error came from `#[tracing::instrument(err)]` on `incus.create_block_volume`: that span records any `Err` the method returns, including the 409 the caller then tolerates. The real failure was further down the same attempt (enrollment issuance), and the 409 error hid it.

## Fix

- `IncusClient::create_block_volume` returns `VolumeCreation::Created` or `VolumeCreation::AlreadyExists`, and maps incusd's 409 for a taken name to `AlreadyExists`. The span stays clean on an expected retry, and real failures are still errors.
- `IncusFleet::create` drops its own 409 check (`volume_exists`).
- A new incus_client `test-support` feature adds `IncusClient::over_plain_http`, so hosted_runtimes can run `IncusFleet` against wiremock without mTLS. Two new fleet tests:
  - a retried create where the volume already exists goes on to create the instance;
  - destroying a computer whose instance was never created still deletes its data volume. A terminal Create failure gives up as `Crashed { retry: None }` (shown as Failed) and keeps the volume for a team Retry. Release or retention runs `Destroy`, which deletes the volume even when no instance exists.
- Docs: incus_client `AGENTS.md` gotchas, and the data-disk paragraph in `docs/architecture/macro-computers.md`.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
