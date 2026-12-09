---
pr: 4752
title: "fix crane mkCargoDerivation for cache wasm"
date: 2026-07-13
area: "unknown"
crates: []
paths:
  - "nix/tauri-desktop.nix"
severity: user-facing
source: enriched
---

# fix crane mkCargoDerivation for cache wasm

[#4752](https://github.com/macro-inc/macro/pull/4752), merged 2026-07-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`nix/tauri-desktop.nix` sets `cargoArtifacts = null` for the cache WASM Cargo derivation. That disables reuse of a prebuilt Cargo artifact set for that derivation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
