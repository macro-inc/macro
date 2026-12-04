---
pr: 4731
title: "fix clang for rdfkafka on darwin nix"
date: 2026-07-10
area: "unknown"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: enriched
---

# fix clang for rdfkafka on darwin nix

[#4731](https://github.com/macro-inc/macro/pull/4731), merged 2026-07-10.

## Symptom

The native macOS build of bundled librdkafka encountered incompatible C++ headers.

## Root cause

The Nix clang wrapper targeted `arm64-apple-darwin`, while the build passed an `arm64-apple-macosx` target flag.

## Fix

In `nix/cloud-storage.nix`, use Apple's clang and clang++ for native Darwin compilation. Keep the Nix-provided build dependencies and cross-compilation toolchain.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
