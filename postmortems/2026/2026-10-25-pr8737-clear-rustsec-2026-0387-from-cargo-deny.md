---
pr: 8737
title: "fix(deps): clear RUSTSEC-2026-0387 from cargo-deny"
date: 2026-10-25
area: "deps"
crates: []
paths:
  - "Cargo.lock"
  - "deny.toml"
severity: user-facing
source: backfilled
---

# fix(deps): clear RUSTSEC-2026-0387 from cargo-deny

[#8737](https://github.com/macro-inc/macro/pull/8737), merged 2026-10-25.

## Symptom

_not recorded_

## Root cause

cargo-deny fails on every open pull request since RUSTSEC-2026-0387 was published. The advisory covers non-constant-time operations in `crypto-bigint` below 0.7.6.

## Fix

- **0.7 copy:** `cargo update -p crypto-bigint@0.7.5` takes it to the patched 0.7.6. Lockfile only.
- **0.5 copy:** `crypto-bigint 0.5.5` has no patched release. It is reached only through `aws-sigv4`'s optional SigV4a (ECDSA) feature, via `aws-msk-iam-sasl-signer` → `kafka_util`. The advisory is ignored for it in `deny.toml`, with that reason, the same way earlier unpatched advisories are handled.

`cargo deny check advisories` passes locally.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
