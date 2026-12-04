---
pr: 5536
title: "fix(ci): restore desktop Nix builds"
date: 2026-08-10
area: "ci"
crates: []
paths:
  - ".github/workflows/check_node_modules_nix.yml"
  - "justfile"
  - "nix/tauri-desktop.nix"
  - "tooling/scripts/update-node-modules-hash.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/check_node_modules_nix.rs"
severity: ci
source: enriched
---

# fix(ci): restore desktop Nix builds

[#5536](https://github.com/macro-inc/macro/pull/5536), merged 2026-08-10.

## Symptom

Desktop Nix builds failed in CI when the WASM tool version no longer matched the lockfile.

## Root cause

`nix/tauri-desktop.nix` selected an unpinned `wasm-bindgen-cli`. A cached fixed-output dependency build could also conceal changes to JavaScript inputs.

## Fix

`nix/tauri-desktop.nix` pins the WASM CLI to the version required by the lockfile. The node modules hash updater and CI force a rebuild after the initial build to validate the declared hash.

## How it was found

_not recorded_

## Prevention

`.github/workflows/check_node_modules_nix.yml` and its workflow generator force verification of the fixed-output derivation.

## Prior art

None found.
