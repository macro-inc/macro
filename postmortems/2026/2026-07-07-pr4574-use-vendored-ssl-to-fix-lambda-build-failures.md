---
pr: 4574
title: "fix(kafka): use vendored ssl to fix lambda build failures"
date: 2026-07-07
area: "kafka"
crates: []
paths:
  - "nix/cloud-storage.nix"
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/Cargo.toml"
severity: user-facing
source: enriched
---

# fix(kafka): use vendored ssl to fix lambda build failures

[#4574](https://github.com/macro-inc/macro/pull/4574), merged 2026-07-07.

## Symptom

Kafka-enabled Lambda cross-builds failed while compiling or linking native dependencies.

## Root cause

The Zig compiler did not inherit the Nix wrapper's curl include flags. The host OpenSSL libraries also required a newer glibc than the Lambda target.

## Fix

Enable the vendored SSL feature for `rdkafka` in the workspace manifest. In `nix/cloud-storage.nix`, pass curl headers explicitly, make Perl available and enable vendored OpenSSL in Lambda builds while retaining host OpenSSL for local builds.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4560](https://github.com/macro-inc/macro/pull/4560): Earlier change to statically link Kafka in these builds.
