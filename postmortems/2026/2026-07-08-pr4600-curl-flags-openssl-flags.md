---
pr: 4600
title: "fix(local): curl flags, openssl flags"
date: 2026-07-08
area: "local"
crates: []
paths:
  - "nix/cloud-storage.nix"
  - "rust/cloud-storage/tools/xtask/crates/xtask_local/src/local/build/zigbuild.rs"
severity: user-facing
source: enriched
---

# fix(local): curl flags, openssl flags

[#4600](https://github.com/macro-inc/macro/pull/4600), merged 2026-07-08.

## Symptom

Linux cross builds could fail to find the curl headers or build vendored OpenSSL.

## Root cause

`zig cc` did not use the Nix compiler wrapper flags that exposed curl headers. The shell also disabled OpenSSL vendoring, and the vendored OpenSSL configure script required Perl.

## Fix

`nix/cloud-storage.nix` sets target-specific curl include flags for C and C++ on both Linux architectures and adds Perl. `zigbuild.rs` enables OpenSSL vendoring for the cross build.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4566](https://github.com/macro-inc/macro/pull/4566): Added curl headers for the host build.
- [#4574](https://github.com/macro-inc/macro/pull/4574): Earlier change to use vendored SSL for Lambda builds.
