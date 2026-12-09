---
pr: 4560
title: "fix(kafka): use statically linked kafka"
date: 2026-07-07
area: "kafka"
crates: []
paths:
  - "nix/cloud-storage.nix"
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/Cargo.toml"
  - "rust/cloud-storage/tools/xtask/crates/xtask_local/Cargo.toml"
  - "rust/cloud-storage/tools/xtask/crates/xtask_local/src/local/kafka.rs"
severity: user-facing
source: enriched
---

# fix(kafka): use statically linked kafka

[#4560](https://github.com/macro-inc/macro/pull/4560), merged 2026-07-07.

## Symptom

_not recorded_

## Root cause

The Kafka client configuration depended on a system librdkafka. The patch also documents a Linux header search ordering problem when building bundled C++ sources with `glibc.dev` in the input list.

## Fix

Enable the bundled librdkafka CMake build in `Cargo.toml` and provide CMake in `nix/cloud-storage.nix`. Remove the system librdkafka and direct `glibc.dev` inputs.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
